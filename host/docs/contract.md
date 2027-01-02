---
title: The contract
description: "What of tehas is public and how it stays compatible in 2.x, as amended for 2.1, 2.3 and 2.4, what is internal and may change, how a program starts work for a person, what changed in 2.0 and for whom, and the exit statuses of every public command."
---

# The contract

This page says what a person or a program may rely on in tehas 2.x. What it
names public stays compatible through every 2.x release: within 2.x a public
name is only added, never renamed, removed or given a new meaning, save what
[Amended for 2.1](#amended-for-21) changes for 2.1. Everything it does not
name public is internal and may change in any release.

2.0 is a major release. What it changed is listed once, in
[Changed in 2.0](#changed-in-20), each change with its readers and what an
adopter does.

## Amended for 2.1

Amended by the owner, 2026-12-07. For 2.1 a working upgrade replaces three
promises of this page: that a public name is only added, never renamed,
removed or given a new meaning ([the rules for 2.x](#the-rules-for-2x));
that a setting of a feature 2.0 took out of core stays ignored through 2.x
([What 2.0 does with a setting](#what-20-does-with-a-setting)); and the
freeze of `tehas-ports` for callers and implementers (ports spec, Decided
81). In their place, a host running 2.0 (factory 2.0.x, industry 2.0.x,
Obeya 1.x) upgrades to the release candidates of factory 2.1, industry 2.1
and Obeya 2.0 and works afterwards: the upgrade carries its settings, data,
stores and pins across, and nothing keeps serving, beside the new, a shape,
API or settings reader of 2.0 that the upgrade replaces. The promises of
[the rules for 2.x](#the-rules-for-2x) that keep an old name accepted, the
MCP protocol revisions, the names of the `PI_ENSEMBLE_*` cycle inputs (a
name pi-rukas renames is taken under the old and the new name through 2.x)
and the driver labels and words, are not such shapes and stand. The 2.1
alphas and betas owe no compatibility, with 2.0 or with each other.

The amendment covers every place on this page that states the add-only
promise: the opening of this page, [What is frozen and
how](#what-is-frozen-and-how) with its surface list, [the rules for
2.x](#the-rules-for-2x) and [Settings and the knob
rule](#settings-and-the-knob-rule), and the ignored settings promise of
[What 2.0 does with a setting](#what-20-does-with-a-setting). Each of them
reads, until the 2.1.0 final, as this section says.

After the 2.1.0 final, for each of the three promises:

- **Add-only.** A public name of this page is only added again, within
  2.1.x. The plugin interfaces (the plugin WIT world), the versioned served
  APIs and the annex declarations only gain through 2.x, and so do the
  [shapes fixed for 2.1](#features-still-being-built).
- **Settings 2.0 took out of core.** The promise does not return. The
  upgrade to 2.1 carries settings across, and no reader of the old lines is
  kept; a setting is only added again within 2.1.x, as the add-only rule
  says.
- **The freeze of `tehas-ports`.** It binds again within 2.1.x, as Decided
  81 of the ports spec states it, from the shape the 2.1.0 final ships.

## Amended for 2.3

Amended 2026-12-23. [Cycle inputs](#cycle-inputs) freezes what is mounted in
a cycle's container. For 2.3 it is given one mount more: the folder of its
supervisor's socket, `<workspace>.state/forge`, at `/run/tehas/forge`,
read-only. The folder holds one socket, `forge.sock`, bound by `tehas work`
on the host with mode 0600 in a folder of mode 0700, and no token: on the
direct path the supervisor keeps its tokens in its own memory and lends each
call its own.
No other mount changes. The relay's mount stays
until the relay goes; its removal joins this entry then.

One variable is added, `TEHAS_GH=forge`, for a cycle and a planning turn: with
it `gh` in the container is [tehas-forge](/tools-adapter#tehas-forge). The start
leaves it out, and `gh` is the provider's plugin's as before, where tehas-forge
would serve the container less: the socket is not served, the image has no
switch for it or a `gh` of its own before it, the upstream does not know the
scope words below, or the App lacks a permission the calls are lent. The start's
log and `tehas status` say which. The variable chooses a program and takes no
right away: the container still holds its token, for git and for `gh pr ready`
and the two reads of what a branch requires, which tehas-forge does not serve and
the plugin's `gh` sends for a cycle ([their forms](/tools-adapter#tehas-forge)).
None of the three is in the journal or counts among the cycle's 50 writes. tehas-forge
itself holds no token. A dev session keeps the plugin's `gh` through 2.3; that
changes in 2.4.

A planning turn's and a dev session's containers, which are given what a
cycle's is given, are given the same folder of their own state, read-only
at `/run/tehas/forge`: `<name>-plan-<issue>.state/forge` for a turn and
`~/tehas/dev/<name>.state/forge` for a session. `tehas plan` and `tehas dev`
bind its socket themselves just before the container starts, serve it while
the container runs, as the session (`Ours(Session)`), lending each call the
token below, and end it and remove the socket when the container
ends, or when the command stops before. They set no mark of their own: the
supervisor rides the cycles' socket, and the command's own calls keep the
console's.

Where the host names an upstream (`TEHAS_ADAPTER_UPSTREAM`) the socket is
served the same way, and for these containers no token is made, held or lent.
Each call carries a scope word, and the adapter host itself writes what the
upstream may lend that one call, by the word and the port, as one of four
words: a cycle's calls on the ports `blueprint-writes` and `ticket-writes` go
as `cycle-issues` (Issues write, Metadata read), a read on such a port, as the
one inside an edit, among them; every other call of a cycle, a turn or a
session on the App's token goes as `cycle-lend` (the permissions of `tehasbot
adapter-token --lend`), or as `session` where the upstream refuses that word
(see the known limits below), which a cycle's `merge-as` never does; and every
call of theirs on a read-only instance goes as `read`.
A container's frame that names a scope is refused.

A cycle may ask one merge, `merge-as`, on the direct path and behind an
upstream alike: of a change of the instance's own project that the factory's
own account opened, at the exact commit it names and into the base it names.
From 2.4 the supervisor lets it through only where the instance says
`TEHAS_CYCLE_MERGE=on` and the repository's `.pi/work.json` says
`"autoMerge": true` on the branch the cycle starts from, both read once at its
start. It then has to be a pull request of the cycle's own: one that it or an
earlier attempt on its issue opened through forge.sock with `open-change`, or
the one it continues, with its issue's branch as the head and the branch it
started from as the base. Any other is `forbidden` with nothing sent, and a
`rule` of one word:

- `merge-setting`, `merge-file`, `merge-both`: the instance's setting, the
  repository's file or neither allows it.
- `merge-base`: it names another base.
- `merge-own`: the pull request is not known as the cycle's own, or its branch
  is not. One whose open got no answer, or that was opened with the token
  itself, is not known, and a person merges it.
- `merge-held`: right before the merge the host reads anew whether a hold, a
  label or a comment that would refuse a start, stands on the issue, on its
  epic or on the pull request, and where one does, or that cannot be read, the
  pull request stays open for a person.

Where the read of the branch fails, the merge ends as that read did, unsent.
One that had no answer does not count against the cycle's 50 writes.
The host looks at no checks and no reviews: only the protection of the base at
the code host holds a merge back for those. A program in the container that
uses the container's own token does not pass this road, and none of it holds
there. The code host's merge takes no base, so one changed between the last
read and the merge is not seen.
The host asks that one call under the merge grant and no other call of the
cycle. The method `merge`, which names no base, is refused to every container,
and `merge-as` to a planning turn and to a session on the App's token, and any
merge on a read-only instance, before anything is sent.

A dev session on a person's token (`--login`) has it too, served as that
person. Each call but the two addresses below is asked with the person's own
token and no other. The
command reads it from the login's folder at that call, with its end and the
account the provider said it is, and keeps it past none. A token that is
gone, past its end or of another account answers `signed-out`, and nothing
is sent. The token is in no frame and no reply of the container's. Behind an
upstream it is the same: the call goes there with the person's token, as the
login check's does, and with no scope word. Its supervisor rides the
console's socket, the one that serves a person's token, with one connection
at most and only while a call waits. The methods it is served are those of
forge.sock's own list, the ones a command of a container has a use for:
fewer than a person's token serves elsewhere
([the adapter host](#adapter)). `merge-as` is among them where the person
may merge, and an issue's `edit`, which answers `refused` of `unsupported`
with nothing sent. A method off the list, such as `propose`, `merge` and a
ticket's `file`, answers `forbidden` with nothing sent. What it writes is
the person's own and is never marked as the factory's. On a
[read-only](/operating#read-only) instance it writes nothing.

The dispatcher takes some labels and comments of an allowed account as that
person's word to start work, and cannot tell the person from a session that
writes in their name. So the supervisor refuses these from a person's
session before anything of them is sent, as `forbidden` with a `rule` of one
word:

- `person-mark`: `mark`, `unmark` and `ensure-mark` of a label of tehas's
  own, by the names the instance gives them, in any case, and of any name
  that begins with `tehas:`. Only `tehas:finish` passes, which starts no
  cycle by itself. Labels that are not tehas's pass.
- `person-start`: a comment, on an issue or a pull request, that holds the
  opening of a `tehas:blocked` marker, or that is the one line `Start #<number>
  on <sum>`, whatever number and sum it names. No release from 2.4 on starts
  anything on that line; it is refused until 3.0 because a host on an older one
  may.
- `person-retry`: a comment whose whole text is `retry`, `retry-text` or the
  label of one of the two.

Each write of a person's session that was sent leaves one line in
`~/tehas/state/person-writes.log`: the time, the login, the method, the
number and how it ended, `maybe-sent` where that is not known. No title,
text or token is in it. The file is of mode 600, no container is given it,
no link is followed at its name, and past 1 MiB its older half goes. A line
that cannot be written stops no write and is said once on the session's
terminal. A command killed during a call leaves no line of that call.

Its writes are held to the project's id on record as the relay's are: the
first write on each of its connections to the adapter host asks the
project's id there, and a project deleted and made again under its name, or
a record that cannot be read, is written on through neither road.

A merge that is not refused before, a cycle's or that of a session on a
person's token, goes through the factory's journal: its row is on record before
the code host is asked. Two ends of a
merge are the supervisor's own, with nothing sent, each `unavailable` of
`timeout` with a `rule` of one word:

- `not-recorded`, not sent: the journal could not record it, or not in time.
  So ends also the second of two merges a session asks for at once, whichever
  pull requests they are of. Ask again.
- `earlier-merge`, maybe sent: an earlier merge of the same pull request, by
  either method and at any commit, has an end that is not known. It may have
  been made; this one was not sent. Read the pull request. It is held until
  that row is settled, which a poll does by a read; a cycle's own rows are
  settled once the cycle has ended.

A merge that was sent is answered as the code host answered it, also where the
journal could not close its row. A client that does not know a word reads the
outcome alone.

Through forge.sock every session may also ask two addresses, that of an
issue, ticket or pull request of its own project by its number and that of
the project's page. Both send nothing to the code host and are lent no token
and no scope word; another project's is refused.

Known limits of forge.sock in 2.3:

- An upstream may refuse the word `cycle-lend` itself: the App's installation
  lacks read on Actions, Checks or Commit statuses, or the upstream is older
  than the word. The same call then goes once more as `session`, the same
  permissions without those three reads. The upstream refuses the word before
  it sends anything of the call to the code host, so a write is made once and
  counted once.
  No other refusal is asked again: not the code host's own, and not a write
  whose answer was lost. What needs a missing read is answered `forbidden`, as
  the checks of a change are, and the runs where the adapter reads them. An
  adapter without `runs` answers them `refused` of `unsupported`, with or
  without the right.
- The adapter host remembers that refusal for an hour, in its memory alone, and
  asks `session` at once. Then one call tries `cycle-lend` again. A restart of
  the host asks anew. Its log has one line when calls begin to go as `session`,
  which names the three reads, for the upstream does not say which one is
  missing, and one when `cycle-lend` is taken again. To end it, grant the App
  read on Actions, Checks and Commit statuses and accept the new permissions on
  its installation, or upgrade the industry that does not know the word.
- A cycle's merge never goes as `session`: there the App needs read on
  Actions, Checks and Commit statuses, and the upstream has to know
  `cycle-lend`. Else the merge is answered `forbidden`, with `not-served`
  where the word is not known. A start that finds either leaves the
  container the plugin's `gh`, as above.
- An upstream that does not know the word `cycle-issues` refuses a cycle's
  issue writes. The container is answered `forbidden` with the word
  `not-served`: the upstream does not serve this call yet. The call is not
  asked again under any word, and is none of the cycle's 50. The relay serves a
  cycle's issue writes there as before, and a read-only instance's calls are
  served. So are those of a session on a person's token, which carry no word:
  what is not served to it is told `refused` of `unsupported`.
- [Read-only](/operating#read-only) is read when a session starts. Behind an
  upstream a cycle, a turn or a dev session that is open when
  `TEHAS_READ_ONLY=on` is set keeps the word it began with, and on either path
  a cycle's rules and a person's session keep what they began with: they may
  write until they end.
- `tehas plan` and `tehas dev` start none where the console finds
  no adapter host. For a session on a person's token one line says that the
  container has no code host command.
- On the direct path the supervisor keeps the App's token in its memory for
  the cycle's life, renewed as it ages, where the relay asks for it at each
  write.
- On the direct path its calls but a cycle's issue writes and a person's are
  lent the token of `tehasbot adapter-token --lend`: the container's own permissions with
  Actions, Checks and Statuses read, kept in `state/adapter-lend` (mode 700)
  and given to no container. Where the installation lacks one of those reads
  the container's own token is lent, a line says so, and the code host
  refuses the reads of checks and runs.
- A supervisor holds at most 2 of the cycles' socket's 4 places, and a
  planning turn's and a dev session's on the App's token ride the same
  socket as a cycle's. Any two busy supervisors, of cycles, turns or
  sessions, fill the 4, and a further call of any of them, a cycle's status
  pass and its attachment checker included, is refused unsent until a place
  frees
  ([the cycles' socket](#adapter)).
- A planning turn's and a dev session's writes through it have their texts
  masked, as a cycle's have, but for the host's own names, a private model
  host and the mail address, which only a cycle's have hidden. The relay's
  other rules bind a cycle's writes alone: no count of 50 holds them, and
  their mentions are not broken. The session's scope still holds them to the
  writes of changes; it writes no issue. A session on a person's token has no
  such scope, and its texts are the person's own, sent as they are: it writes
  what the methods it is served and the person's own rights allow, issues too.
- A method served to a person's token may still be refused whole, with
  nothing sent: the adapter host refuses a person's call whose routes in the
  adapter hold a GraphQL document or a search. With the GitHub adapter of
  this release these are `blueprint`, `comments` and `search` of issues,
  `ticket`, `recent`, `marks` and `label-names` of tickets, and `change`,
  `changes` and `conversation` of pull requests. That adapter serves no
  `set-draft` either, to anybody. A session on a person's token hears each of
  these as `refused` of `unsupported`: not served yet, and never as an empty
  list.
- What a person's session can still do to work the person approved: where the
  person set `tehas:plan`, a comment of the session steers that plan, and
  [a plan without open points](/operating#a-plan-with-no-open-points) is then
  built. A merge, or an edit of a pull request that no longer names an issue
  it closes, can end what held a start the person had approved.
- A call of a person's session holds one place of the console's socket while
  it runs, the kept one where that is free. A person's command that asks in
  that moment takes a shared place, and is refused where all 13 are taken.
- A socket path past 107 bytes, which a long `TEHAS_WORK_DIR`, a long
  project name or a long session name makes, cannot be bound: the cycle,
  turn or session runs without it and says so in one line, and a cycle's
  relay serves.
- The socket is the host user's, mode 0600, and the container runs as that
  user. A container run as another user, as a rootless or remapped Docker
  makes it, cannot connect.

2.3 adds one command, `tehas plugin take <name> <commit>`, and the word
`plugin-take` in `features` of `tehas api --json`, by which a program knows
that the factory has it. It takes the code of a pinned plugin from standard
input in place of the network, for a factory that cannot fetch the plugin
itself.

- **What it reads.** A git pack of that one commit: the commit, its folders
  and its files, whole, with no history and nothing else.
- **Which commit.** Only the one the settings run the plugin at: the commit
  in `TEHAS_PLUGINS`, or for a plugin pinned at a version the commit of its
  grants line. The settings are written first, then `take` is run, then
  `tehas update`. `tehas update` still asks the repository for a version's
  tag, so a plugin whose repository the factory cannot ask is pinned by its
  commit.
- **What it checks.** git works out the name of each object from its bytes,
  so the commit in the settings decides, whoever made the pack. A pack is
  refused when an object is damaged or missing, when it holds another
  commit, or anything beside the commit, and when it is over a limit. An
  object written as a change to another one is missing when that other one
  is not in the pack, even if the plugin's store has it. A submodule's
  commit is not in the pack and is not missed: as `tehas update` does,
  `take` leaves it out. An object that breaks a rule of git's own strict
  check, such as a file named `.git`, counts as damaged, and so does one
  whose packed bytes are padded with blocks that hold nothing, past an
  eighth more than its own size and 64 bytes. A pack that git itself writes
  is taken at every compression setting.
- **The limits.** 64 MiB for the pack, 32 MiB for one object unpacked,
  256 MiB for all of them unpacked, and 100,000 objects. They are counted
  while the pack is read, and the first one passed ends it. git runs under a
  memory limit too, and a pack that makes it pass that one is refused, with
  status 3. The whole command has 120 seconds. That one says nothing of the
  pack, which may pass at the next try, so its status is 75. The limits are
  no settings. A later 2.x release may raise one and lowers none.
- **The writer's end.** `take` stops reading as soon as it knows its answer:
  at once when the store holds the commit whole already, and at the first
  thing it refuses. A program that is still writing then finds its pipe
  closed. That is no answer: the exit status alone counts, 0 among them.
- **What it changes.** The plugin's store under `~/tehas/plugins/<name>`,
  and nothing else. A commit the store holds whole already is left as it is.
  After a `take` that exits 0, `tehas update` finds the commit there and
  asks no network for the code.
- **What it leaves.** Nothing of a pack that was not taken. What `take`
  keeps on disk while it works is held to the same limits and is gone when
  it ends, whatever its status. When it is killed or the host loses its
  power half way, the commit does not count as held, and the next `take` of
  that plugin, or `tehas update`, clears what was left.
- **What it does not do.** It approves nothing and starts nothing: the
  review, the grants and the checks of `tehas update` are asked of this
  plugin as of any other.

It runs as the factory's own user. Standard output stays empty; a refusal is
one line on standard error that names the plugin and what is wrong, with a
name from the pack shown escaped. The line's words are not frozen, the
[statuses](#tehas-plugin) are.

2.3 also adds `tehas plugin disable <name>` and `tehas plugin remove <name>`,
each with `--yes <commit>`. They are the first plugin commands that write
`instance.env`: `disable` the line `TEHAS_PLUGINS_OFF`, `remove` the lines
`TEHAS_PLUGINS`, `TEHAS_PLUGIN_GRANTS_<NAME>` and `TEHAS_PLUGINS_OFF`. A
person says yes on a terminal, or `--yes` names the whole commit that runs.
With `TEHAS_MANAGER_VERSION` or `TEHAS_MANAGER_NAME` set in
`~/.config/tehas/env` they write nothing and exit 78, with no flag past it.

`tehas plugin update <name> [<version>|<commit>]`, with `--yes <commit>` and
`--tokens <number>`, asks for one yes, writes the lines `TEHAS_PLUGINS` and
`TEHAS_PLUGIN_GRANTS_<NAME>` that `tehas plugin review` names for the commit it
showed, and runs the plugins' step of `tehas update`. With no version named it
goes to the newest final release, a tag of `v` and three numbers alone, and not
to an older one than the version set; the order against a commit cannot be
told, and it says so. The tokens of a `model` grant are the lower of the
plugin's ask and the grant there is; `--tokens` names less, or more up to the
ask, which `--yes` does not answer for. Settings that name the version already
are not written again: the step runs without a question when the plugin is not
on. The same marks stop it with 78.

`tehas plugin enable <address>[@<version>|@<commit>]`, with the same two flags,
asks for one yes and writes the same two lines for a plugin that is not there,
under the name its manifest gives, or for one that `TEHAS_PLUGINS_OFF` names,
whose name it takes off that line. With `TEHAS_PLUGIN` off it writes
`TEHAS_PLUGIN=on` too, names each other plugin that starts, and does not run
the step: `tehas update` does. Until then the hooks and skills of a plugin that
was built before act, and nothing else does. Its `--yes` does not answer for
those other plugins, nor for an ask that was not granted before. The same marks
stop it with 78. Adopter action: none.

## Amended for 2.4

Amended 2026-12-28. 2.4 takes the second look of the site out, its listing by
search engines and its count of visitors, the screen of `tehas top`, and
approving a start with a comment. The six settings named below stay accepted
until 3.0 with any value: a load warns of the line once and drops it (`IGNORED`
in `console/core/src/settings/load.rs`), and nothing reads one but the look of
an update at `TEHAS_COMMENT_APPROVAL`, named below. Their rows have left
`api/settings-rules.json`, and their names stand in `api/frozen-2.x.txt`,
as do the names of the three labels below.

- **The site has one design.** `TEHAS_DESIGN` chose between two looks,
  `beesknees26` and `pixel`. The pixel design is gone, with
  `fun/theme-pixel.css`, `fun/factory.svg` and `fun/share.png`; every page is
  drawn in `beesknees26`.
  Adopter action: take `TEHAS_DESIGN` out of `instance.env`.
- **A comment approves no start.** `TEHAS_COMMENT_APPROVAL=on` let an account of
  `TEHAS_ALLOWED_LABELERS` approve one with a comment. `tehas:ready` from such
  an account and `tehas start` approve one, as before. A `tehas update` to 2.4
  or later reads the setting, to know which issues to tell
  ([a comment approves no start](/operating#a-comment-approves-no-start)).
  Adopter action: put `tehas:ready` on each issue that tehas names, and take
  `TEHAS_COMMENT_APPROVAL` out of `instance.env` once that update has finished.
- **The pages always ask search engines not to list them.**
  `TEHAS_SITE_INDEXING=on` let them. The answer of a factory that had it off is
  the only one now: `noindex` on every answer, a `/robots.txt` that disallows
  everything, and no `/sitemap.xml`.
  Adopter action: a site that is to be listed needs a site of its own before
  the update to 2.4. Take `TEHAS_SITE_INDEXING` out of `instance.env` after it.
- **The site counts no visitors.** `TEHAS_SITE_ANALYTICS_SRC`,
  `TEHAS_SITE_ANALYTICS_NAME` and `TEHAS_SITE_ANALYTICS_COOKIE` put a script of
  another site in every page. No page loads one. `tehas analytics`, the
  factory's own runs, is unchanged.
  Adopter action: a site that is to count visitors needs a site of its own
  before the update to 2.4. Take the three out of `instance.env` after it.
- **`tehas top` shows nothing any more.** The command and its flags stay valid
  until 3.0. Its [exit statuses](#tehas-top) name what shows the same.
  Adopter action: take `tehas top` out of your scripts.
- **`tehas:refine` starts nothing.** The labels `tehas:refine`,
  `tehas:refined` and `tehas:replaced` stay valid until 3.0 and have left
  `host/labels.tsv`: no session starts by one, `tehas setup` and `tehas labels`
  make none, and tehas takes none off. An open issue with `tehas:refine` is
  told so once. While the label is on an issue, [no cycle starts
  there](/operating#an-issue-that-carries-tehasrefine) by `tehas:ready`,
  `tehas:blocked` or `tehas start`, and none is started again after an outage
  of the model's provider. An answered retry of a park, a refresh and
  `tehas:finish` go on. A cycle that parks as
  `underspecified` or `too-large` waits for a person. A planning question has
  no choice **File as a new issue**. `ticket.acted` names no `Refine`, and the
  dispatcher closes no issue, so `ticket.closed` comes only of a close on
  record that got no answer; the schemas of both events are as
  they were. An open planning session that is not one of `tehas:plan` ends once
  its running turn is over, with one comment that says what is left of it. What
  waited on the issue to go on by itself is given up with that end, and the
  comment names it: the start again after an outage, a refresh that was asked
  for, the finish of a cycle that failed on the code host's side, and the
  question of a park that got no answer. What is asked for after the end goes
  on.
  A session on a person's login may set and take off `tehas:finish` and no other
  label of tehas's (`person-mark`).
  Records that name the label, `auto` or `refined` are read.
  Adopter action: apply `tehas:plan` to plan an issue, split one that is too
  large, leave `tehas:refine` on each issue where you want no cycle and take it
  off where what waits may start, answer or end
  your open planning sessions before the update, and stop each program that
  sets `tehas:refine` or answers **File as a new issue**.
- **A cycle's end says whose fault it was.** `cycle.ended` and a work line of
  `tehas history --json` have two more optional fields, `faultClass` and `retry`
  ([Whose fault it was](/api#whose-fault-it-was)), and `runs` of
  `analytics.db` the columns `fault_class` and `retry`. The MCP tools
  `factory_sessions` and `factory_session` give the two fields of a work run
  from there. The five words are a closed set. `end`, `outcome` and what tehas starts again by itself are as
  they were. The state store goes to schema 39 with the update, which adds
  `cycle_history.fault_class` and `cycle_history.retry`; an end from before it
  has neither, and none is worked out for it.
  `tehas export` does not say it.
  Readers: a program that reads the events, `tehas history --json` or an
  analytics copy.
  Adopter action: none to go up. A release before 2.4 does not read a store of
  schema 39. To go back to one, put back the copy that the update made, as
  [To go back to an older release](/operating#backups-and-restore) says. What
  was recorded after the copy was made is lost.

## Public and internal

Public:

- the `tehas` commands, their flags and their [exit statuses](#exit-statuses);
- the settings of `api/settings-rules.json`, by the [knob rule](#settings-and-the-knob-rule);
- the labels of `host/labels.tsv`, and what the dispatcher does with each;
- the `--json` objects that have a schema in `api/` (`api/<name>.schema.json`),
  and `tehas api --json`. One carries a name past its use: `tehas status
  --json` writes `paused.label` always false from 2.0 on, kept for the 2.x
  promise and removed in 3.0; read `paused.local`;
- the tools of [the MCP server](/mcp-server#the-tools), their arguments and
  their answers;
- the files `~/.config/tehas/env` and the instance directory's layout;
  `TEHAS_MANAGER_VERSION` in `~/.config/tehas/env` is the version of the
  program that manages the factory, written by that program and shown by
  health;
- [the upgrade to 2.0](#upgrading-to-20) by `tehas update`, with the state
  store and analytics migrated;
- [the cycle inputs rule](#cycle-inputs);
- the host namespace `/host/` and [the host bridge](/api#the-host-bridge);
- [analytics.db at schema 8](#analyticsdb);
- [the commands of other parts](#the-commands-of-other-parts): the rule by
  which `tehas <part>` runs `tehas-<part>`, the words kept for the parts,
  and the front a release carries in its tarball.

Internal:

- `tehasbot`, the units' command, every verb of it;
- the `console` program and its subcommands;
- `store`, `attach`, `analytics`, `tehas-dispatch`, `tehas-cycle`,
  `tehas-forge` and `tehas-mcp` as programs, and their verbs and statuses;
- everything under `~/tehas/live/`, `~/tehas/state/` and `~/tehas/logs/`. The
  dashboard reads `live/`; a program asks a command;
- the environment names the settings load keeps for the units and the tests
  other than the public ones above, and every `TEHAS_*_CMD` and `TEHAS_*_WAIT`
  test hook;
- `install.sh` and `bootstrap.sh` and their statuses: `tehas update` and
  `tehas setup` are the commands;
- the tickets port and the GitHub adapter of [the forge page](/forge): tehas
  2.0 promises no forge interface;
- the flags of `tehas plan`, which the dispatcher writes for a planning turn,
  `tehas index --before-cycle`, the dispatcher's, and `tehas disk --publish`,
  the cleaner's. `api/commands.txt` marks them `internal`;
- every [feature still being built](#features-still-being-built).

## Starting work for a person

A program on the host starts work for a person in one way: `tehas start
<issue>`, called for a person who is signed in to that program. The program
answers for who the person is and that they may approve work; tehas records
the approval as the host's (`how: host`), binds the issue's title and text,
and the next poll starts it under the rules every start passes. [tehas
start](/api#tehas-start) has the command and its object.

A person who is not working through such a program approves on the issue,
with `tehas:ready` from an account of `TEHAS_ALLOWED_LABELERS`. Authorisation
is who applied the label: the dispatcher reads the label events and compares
the account with the list.

A program answers a question an issue waits on for a person with
[tehas answer](/api#tehas-answer) `--by <login>`, which must be an account of
`TEHAS_ALLOWED_LABELERS`, and reads the question and its choices with
[tehas question](/api#tehas-question).

No other path starts work for a person. The millwright's own `tehas:ready`
starts only an epic's sub-issues under `TEHAS_MILLWRIGHT_EPICS=on`, and only
when the millwright is a second app (`TEHAS_MILLWRIGHT_APP`): a `tehas:ready`
the factory's own bot applies is never the millwright's. On any other issue
the poll takes it off, as it does an outsider's.

A person's approval of an epic covers the sub-issues that were open at that
moment, with the titles and texts they had. One written, changed or opened
again after it does not get its first start from it. An epic that is closed and
opened again after the approval, by anyone, has lost it: no sub-issue gets its
first start or a planning session from it until a person applies `tehas:ready`
to the epic again. `tehas:ready` taken off the epic, by any account but the
factory's own, ends that approval for the sub-issues that ran already too: [no
retry or refresh begins on them](/operating#the-millwright), nor a
finish that no person asked for, and no planning turn that waited or answer of
the millwright goes on, until a person applies the label again, to the epic, as
they stand then, or to the sub-issue. A planning session that a person's own
label on the sub-issue opened does not ask for it. One that the millwright's
label opened asks the epic its issue was under when it opened; one opened by a
release that kept no record of that asks the epic its issue is under now.
A known limit in 2.3: tehas does not see when an issue was linked to an
epic. An issue written before the approval, and open and unchanged since, that
is linked to the epic after it starts once the millwright sets `tehas:ready` on
it. Such an issue may be one an agent filed as tehas and no person has read.

A comment holds an issue when its first line that is not blank, past any `>`,
begins `<!-- industry:hold` and the name ends there, whatever comes after it;
two programs read it: the industry's workshop, which shows the issue as held,
and the dispatcher, for which it ends an older approval, so that
[nothing begins on the issue](/operating#a-hold-comment) until a person puts
`tehas:ready` on it: no start on an epic, a finished plan
or `tehas start`, no planning on the epic's approval, no retry or
refresh, and no answer of the millwright. For both programs it counts from an
account that may approve, from any app, and from any other account that has
triage rights or more on the repository. The dispatcher asks an issue for one
only on a host that a program manages; on any other host one counts on an issue
that carries `tehas:ready` or `tehas:blocked`, and on the issue of a cycle that
is about to merge its own pull request, unless `state/approval-comments` says
`none`: the first install, or the update from a release before 2.4, found
`TEHAS_COMMENT_APPROVAL` off or not set, or a person wrote it.

## What is frozen and how

The dashboard and the host bridge, `/host/bridge.json`, are legacy in 2.x:
they take no new features, and their removal is planned for 3.0. The
surfaces stay as they are through 2.x and no name is removed, save what
[Amended for 2.1](#amended-for-21) changes for 2.1.

| Surface | Frozen | What holds it |
| --- | --- | --- |
| Settings | Each row of `api/settings-rules.json`: its name, its meaning, and what a missing or malformed value does (exit 78) | `console/tests/settings_rules.rs` |
| Switch grammar | Every switch takes `on`, `off`, `1` and `0`. The manual writes `on` and `off` | The Rust tests of the settings rules |
| Commands | The `tehas` commands, their subcommands and the flags of each, but the flags marked `internal` | `api/commands.txt`, held to the commands tehas knows and to the synopsis lines of each command's text by the tests of `console/src/front.rs` |
| Exit statuses | One meaning per status, and [one table per command](#exit-statuses) | `console/core/src/exit.rs`, the tests of each command, and `console/tests/surface.rs`, which fails when a public command of `api/commands.txt` has no table below |
| Labels | The rows of `host/labels.tsv`: the name, what the dispatcher does with it, and the word of the ports it is (the fourth column, such as `State::Running`) | The dispatcher's and the tidy's tests, and the table's own test in `console/github/tests/table.rs` |
| Store | `tehas update` brings a store of 1.4.x (schema 23) to 2.0's schema, 35 | The store's migration tests |
| analytics.db | `user_version` 8, tables and columns only added | `console/analytics/src/schema.pinned` |
| Factory API | `tehas api --json`: `api`, `features` (words only added), `flags`, `millwright`, `poll` | `api/api.schema.json` and its samples, and `api/features.txt`, the words of `features` in order, held by `console/tests/api.rs` |
| `--json` objects | Each object with a schema and samples in `api/`. Fields are only added | `console/tests/json_contract.rs`, which lists every schema in `api/`, holds the samples of its table to the schema and to what their commands print, and names the test that holds each other schema's samples to what its command prints, and the tests of `console/src/front.rs`, which fail when a public `--json` row of `api/commands.txt` has no schema |
| MCP | The tools, their input and output schemas | The MCP server's tests: every answer they read is checked against its tool's output schema, and the cycle status enum against the core's vocabulary; `console/tests/surface.rs` holds each tool, its argument names and the answer fields of its output schema to `api/surface-2.0.txt` |
| `tehas update` | From 1.4.x to 2.0 ([Upgrading to 2.0](#upgrading-to-20)). The release repository and the signing key are built into tehas: the `TEHAS_RELEASE_REPO` line of `host/versions.env` and `host/release/minisign.pub` when the release was built. An instance may name another repository with `TEHAS_RELEASE_REPO` in `instance.env`; the key stays the built-in one | The update's tests, and the tests of `console/core/src/release.rs` |
| Cycle inputs | [The rule below](#cycle-inputs), with the names as pi-rukas has them while it is 0.x; a renamed name is taken under both names through 2.x | `console/cycle/tests/work_container.rs` |
| Events | The envelope's `api` 1, the names in `api/events.txt`, and the fields of the envelope and of each payload in `api/event*.schema.json`: names and fields only added in 2.x | `console/tests/events_contract.rs`, which writes the samples from the code and holds them to the schemas, and `test/kit_events_test.mjs`, which holds the kit's names to `api/events.txt` |
| Host namespace | `/host/` on the factory's origin belongs to the host that fronts the factory's domain: tehas never serves a path under it, and its docs server answers 404 there, which the dashboard reads as no host. The host bridge, `/host/bridge.json`, is `bridge: 1`, by `api/host-bridge.schema.json` and [its rules](/api#the-host-bridge) | `console/tests/host_bridge.rs` (the 404 under `/host/`, the schema and its samples), `console/tests/json_contract.rs`, `test/host_bridge_test.mjs` (what the dashboard keeps of an answer) and `test/dock_test.mjs` (a menu item opens in the dock, and a page item in a new tab with no dock) |
| Plugin pages namespace | `/pages` and every path under `/pages/` on the factory's origin are reserved for plugins from 2.1. tehas 2.0 serves nothing there and answers 404, and tehas adds no manual page, route or file there in 2.x, and a host that fronts the factory's domain claims none of it | `console/tests/host_bridge.rs` (the 404 under `/host/`, extended to `/pages` and `/pages/`) |
| Plugin served state | `~/tehas/plugins/<name>/enablement.json`, `api` 1, is the host's record of whether it serves the plugin, kept beside the fetch's `state.json` and written by tehas alone: from 2.1 a plugin of `TEHAS_PLUGINS` is served only while that record reads as enabled, and a record of off, a file dropped to nothing readable, and no file at all each hold it; `TEHAS_PLUGINS_OFF` names the plugins the host keeps and does not build or serve, and `TEHAS_PLUGINS_MAX` (default 42) bounds how many `TEHAS_PLUGINS` may name. Through 2.x the file keeps its name, its `api` field and these readings, and tehas serves no path under it | `console/core/src/plugin/enablement.rs` (a record reads back as it was written, a file of another shape is no enablement, only a record of on serves), the tests of `console/plugin/src/gate/tests.rs` (the gate holds a plugin its enablement does not read as enabled, and turns it off and on again without removing a file), and the tests of `console/core/src/settings/rules.rs` and `console/core/src/settings/load.rs` (the bound loads at its edge and refuses one over, naming the setting; an off name must be a plugin of the pins) |
| Plugin names | Under the factory's domain, a host name that starts (case-insensitive) with `plugins`, or with `plugin-`, a letter and up to 11 more letters or digits, and then a `.` or `-`, belongs to tehas's plugins in every 2.x release: the edge router sends it to the plugins' gate, which answers 503 when it is not running. Any other host name starting `plugin` (case-insensitive) answers 404, as no plugin can have it. tehas gives no other name there in 2.x, and a host that fronts the factory's domain claims none of these names. A plugin's name is a letter and up to 11 more letters or digits, `a` to `z` and `0` to `9`, through 2.x | `test/edge_test.sh` (the plugins' names go to the gate before anything else, and a name with no plugin and the gate down say so), and the tests of `console/plugin-manifest/src/manifest.rs` (the name a manifest may give) |
| Item and preview names | Under the factory's domain, through 2.x: a host name that starts with `item-`, a number of one to nine digits with no leading zero, and then a `.`, is that item's page and its files, as they lie under `~/tehas/items/<number>`; one that starts `uat-` and such a number and a `.` is the preview of that pull request, the container `tehas-preview-<number>`; and one that starts `uat-main.` is the preview of the default branch, the container `tehas-preview-main`. Any other host name starting `item-` or `uat-` answers 404. tehas gives these names no other meaning in 2.x, and a host that fronts the factory's domain claims none of these names | `test/edge_test.sh` (the router's file names no domain and takes numbers only; the router keeps its protections) |

The surface list in `api/` names the frozen surface in one place: each
public command, subcommand and flag, setting, role, label, `--json` field,
and MCP `tool`, its `arg` names and the `answer` fields of its output schema,
read from the files in the table above. Within 2.x lines are only
added, save what [Amended for 2.1](#amended-for-21) changes for 2.1. A
name the host stops honouring keeps its line until 3.0 takes it out:
`api/frozen-2.x.txt` holds those names, each with its why and when.
`console/tests/surface.rs` fails when one of its names goes, and when
the surface gains a name the list does not have yet. What a building feature
adds is not in it, save the fields of an adapter's route table, which ship in
2.1 ([plugins](#plugins)).

In `tehas status --json` the fields of `running[].progress` and of
`last.progress` describe one driver's steps and may change. The `last` field
holds the factory's last start in a running cycle's row shape: the same
fields, so one reader reads both.

`runningKnown` in `tehas status --json`, from 2.4, says whether `running` is
every running cycle. It is `false` only beside a `state` other than `pass`. A
program takes the factory to run no cycle only on `true` beside an empty
`running`. That says nothing of planning turns, and it is as of `time`: who is
about to stop a host asks `tehas drain`. The field may be missing, as from an
earlier release: `running` then says no more than it did there.

`testFeatures` in `tehas status --json`, with `read`, `features` and `lab`,
reports a lab build, and that a release reads no `TEHAS_TEST_FEATURES`, so a
person can tell a lab host from a release host. A release prints it only
while the variable is set.

The keys of `rows` in `tehas state check --json` are the store's table names.
They are internal: a later release may add, rename or drop a table, and with it
a key. `rows` itself is public.

## The rules for 2.x

These rules hold as [Amended for 2.1](#amended-for-21) says: for 2.1, until
the 2.1.0 final, a working upgrade takes the place of the add-only promise.

- **Readers.** A program that reads a `--json` object, `tehas api --json`,
  `api/settings-rules.json` or an MCP answer ignores a field it does not know.
  A schema in `api/` describes the release that ships it: a later 2.x release
  may add to it. Every object still carries `"api": 1`; what 2.0 took out of
  an object is listed in [Changed in 2.0](#changed-in-20).
- **What 2.x may add.** Within 2.x a field, an enum value or an exit status
  may be added. An existing field, value or exit status keeps its meaning and
  is never removed. A reader treats an enum value it does not know as
  unknown, not as an error. A frozen command that does nothing any more ends
  with 0 and says so in one line on standard error, unless its own row says
  that it refuses.
- **Events.** A new event name, a new gate or a new optional field of a
  payload is added in 2.x. A reader treats an event name it does not know
  as unknown and skips it, as `tehas-ports` reads it as `Unknown`.
  The subject `plugin-<name>` belongs to the plugin `<name>`, and
  `annex-<name>` to the annex `<name>`, its plant and its plugin: tehas
  raises no event whose subject starts `plugin-` or `annex-` in any 2.x
  release, and `api/events.txt` never holds one. How a plugin declares
  and raises its events is 2.1.
- **A gate's answer.** The gate's answer may gain values and fields in
  2.x; a reader that meets one it does not know holds the act. This is the
  one place where a field or a value a reader does not know is not skipped:
  a gate fails closed, as `GateAnswer` and `Verdict` of `tehas-ports` do
  (ports spec, Decided 123). `api/gate-answer.schema.json` describes the
  answer of `api` 1 and gains such an addition as a later 2.x release
  makes it.
- **The flow's states.** The states of the status flow and the `why` of a
  held ticket may gain values in 2.x, plugin phases among them. A reader
  treats a state or a `why` it does not know as unknown.
- **Plugin phase labels.** Labels starting `tehas:p-` belong to plugin
  phases. In 2.x tehas may write them, for display only; the dispatcher
  never acts on them and they never authorise anything (hard rule 5). No
  other core label takes the prefix, and 2.0 neither writes nor reads
  them: the tidy and `tehas labels` leave them as they are. The prefix
  matches the `p-` that named a plugin's panel
  ([Panels leave core](#changed-in-20)).
- **Plugin tool names.** An MCP tool whose name starts `plugin_` is a
  plugin's. The server's own tools are named `factory_*`, and in 2.x core
  adds no tool whose name starts `plugin_`.
- **A plugin view's messages.** From 2.1 a plugin's view and its
  `<tehas-plugin-view>` element talk only on the port of each load, in the
  messages of `api/plugin-view-*.schema.json`, each with `v` 1: `ready` and
  `press` from the view, `context`, `output`, `answer` and `error` from the
  element. The element answers each `ready` with `context`, exactly the
  part (a factory, or null when industry shows the view), the view's id,
  the theme, the locale, the host's protocol version and the framed version
  (the frame's `/_v/<version>/`, or null), and nothing of the person.
  The element refuses a view's message that fits none of its schemas, a
  field it does not know among them, and refuses a type it does not take
  from a view as `unknown`. The element's messages may gain a type, a field
  or an error code in 2.x; a view ignores a field it does not know and reads
  a type or a code it does not know as a refusal. A confirm is always the
  element's own; no message of a view confirms. Plugins are being built, so
  these may change until the release that ships them; the samples beside the
  schemas are held by the tests of `console/core/src/plugin/schema.rs`.
  An embedded UI plugin also sends
  `request` `{id, method, path, body?}` and `subscribe` `{id, path}` on the
  same port, and the element answers with `response` `{id, status, body}`,
  one `event` `{id, name, data}` per event of a stream and one `end`
  `{id, why}` when the stream stops or a call has no response
  (tehas-app/tehas-factory#4485, #4621, plugin standard std4 §9). These
  are for an embedded UI plugin only: a plugin read under an annex whose
  manifest names that annex in `requires.annex`. The element makes no
  network call: it hands each call to the host page's relay, which calls
  only that plugin's own annex, over the annex's door with the annex key
  and the host's session header for the person; the view never holds the
  annex key or any credential of the person, the annex trusts the host and
  never the view, and the frame keeps `connect-src 'none'`. A path is
  relative to the annex's own API root and never an absolute address; the
  host refuses one that is not, and a refused read ends its stream with
  `why` `refused`. The annex's own API root is the root the
  annex gives this factory, so a relayed path never leaves the factory's
  scope. With no relay on the page a call ends `no-relay`, and a
  relay that fails ends it `failed`; a call the element refuses (`malformed`,
  `too-large`, `too-many`, `busy`) gets `error` and no `end`. The element
  and the schemas refuse a path that holds, before the query, `//`;
  `%2E`, `%2F`, `%5C` or `%25`; `%3B` or `%3F` right after a dot or dot dot
  segment; `%C0` or `%C1`; or U+FF0E, U+FF0F, U+FF3C, U+2215, U+2024,
  U+2025, U+FE52, U+FE68 or U+FEFF, raw or percent-encoded as UTF-8 (hex in
  any case). Nothing else is promised: the page's relay still decodes the path once and checks it
  (#4518). A malformed `part` loads no view. The
  relay carries the framed version, and an annex answers one it does not
  serve with `reload`: the element then shows the person its own note,
  outside the frame, whose press builds the frame again. `request` and
  `subscribe` count toward the view's `RATE` as every message of the view
  does, but not toward `LOAD_MAX`, so a room open all day is not cut off;
  the element's messages, events among them, count toward neither. A load
  holds at most 8 calls in flight for each relay, counted across the
  element's loads until each settles, and 4 open streams, and one more is
  answered `busy`; a whole call is at most 16777216 bytes as JSON, where
  every other message of the view is at most 65536, and `response`,
  `event` and `end` are at most `HOST_MAX` bytes each.
- **The merge is a person's.** The merge is a gate whose only policy in 2.x
  is a person. The grant word `merge` is reserved and refused with 78 as not
  in this release; a later release may open it behind an explicit owner
  setting. Approval, `tehas:ready` applied by an account of
  `TEHAS_ALLOWED_LABELERS` (hard rule 5), is never removed by a plugin.
- **A plugin's answer.** From 2.1 a plugin may answer a question, or skip
  it, under a grant `answer:<kind>`, one plugin per kind, and a person's
  answer always wins. Its answer has `how` `plugin`, `by` the bot account,
  and `plugin` naming the plugin and its commit. A reader never takes a
  plugin's answer for a person's act. 2.0 refuses `answer:<kind>` as
  reserved, and nothing in it writes `how` `plugin`. A question waits until
  a person answers it: an answer whose `how` is `plugin` never stops it
  waiting, [tehas question](/api#tehas-question) still prints it, and exit 3
  keeps meaning that no question waits for a person.
- **Building features.** A feature still being built is outside the contract:
  its rows in `api/settings-rules.json` (each marked `"building": true`), its
  key in the `flags` object of `tehas api --json`, its `--json` fields, its
  commands and its MCP tools may change or go until the release that ships
  it. Only a shipped feature's key is guaranteed in `flags`, and
  `api/api.schema.json` requires only those.
  The shapes listed in [shapes fixed for 2.1](#features-still-being-built)
  are the exception: from 2.1.0 they only gain while still building.
- **MCP protocol revisions.** The revisions [the MCP server](/mcp-server)
  accepts at 2.0, 2026-07-28 and 2025-11-25, stay accepted through 2.x. Newer
  ones may be added.
- **pi-rukas names.** When pi-rukas renames a `PI_ENSEMBLE_*` input, tehas
  takes both the old and the new name through 2.x.
- **Driver labels and settings.** The labels `tehas:lean` and `tehas:classic`
  and the words `lean` and `classic` of `TEHAS_DRIVER` are kept, not
  renamed, through 2.x. The lean driver ships in 2.4 and is the only
  driver from then on: `TEHAS_DRIVER=lean` loads, `tehas:lean` starts on lean, and
  a line of `TEHAS_LEAN=off` is refused with 78.
- **The default driver.** Which driver is the default is not contract. From
  2.4 there is one driver, lean.
- **No levers for older APIs.** 2.x keeps no alias, renamed command,
  deprecated flag or setting that brings back a behaviour of 1.x.
- **Release repository and key.** The update reads releases from the
  repository built into tehas and checks them with the key built into tehas,
  as [tehas update](/tools-update#from-a-release) says.

## Deprecated: the MCP server

[The MCP server](/mcp-server) is deprecated from 2.4 and leaves the factory in 3.0, with its
tools, its commands, its settings and its units. Until then it works as before: its address,
its keys and its answers do not change in 2.x. For programs
[the read interface](/read-interface) takes its place, plain JSON over HTTPS, with routes for
most of what they read. There is no MCP server in 3.0, so an agent outside the host reads over
the read interface or runs the commands of [the factory API](/api).

| Tool | Instead |
| --- | --- |
| `factory_status` | `GET /v1/status` |
| `factory_issues` | `GET /v1/issues` |
| `factory_endings` | `GET /v1/endings` |
| `factory_events` | `GET /v1/events` |
| `factory_decisions` | `GET /v1/decisions` |
| `factory_sessions` | `GET /v1/runs` |
| `factory_session` | `GET /v1/runs/{id}` |
| `factory_park` | `GET /v1/issues/{n}/stop` |
| `factory_log` | `GET /v1/runs/{id}/logs/{file}`, in parts and never as gzip |
| `factory_issue` | no single one: `GET /v1/runs?issue=<n>`, `GET /v1/issues/{n}/stop` and the issue on the code host |
| `factory_console` | `tehas console --json`; over the read interface the `console` log of the running cycle |
| `factory_disk` | `tehas disk --json` |
| `factory_search` | none: read the logs and search them |
| `factory_failures` | none: `GET /v1/runs` with its filters has the runs of 30 days to count |
| `factory_outcomes` | none: `tehas analytics copy --json` gives a copy of the database, to count further back |
| `factory_tickets`, `factory_ticket` | none: the code host |
| `factory_git_log`, `factory_git_show`, `factory_git_blame` | none: a clone of the repository |

| Command, setting or unit | Instead |
| --- | --- |
| `tehas mcp` | `tehasbot read serve`, which `tehas-read.service` runs |
| `tehas mcp key` | `tehas read-key make`: a key with rights and an end date, which the factory keeps itself |
| `TEHAS_MCP` | `TEHAS_READ_SERVER` |
| `TEHAS_MCP_KEYS`, `TEHAS_MCP_DASHBOARD_KEYS` | none: `tehas read-key` keeps the keys, and a right takes the place of the two lists |
| `TEHAS_MCP_CHECKOUT` | none: it is of the git tools alone |
| `tehas-mcp.service` | `tehas-read.service` |
| `tehas-mcp-fetch.socket`, `tehas-mcp-fetch@.service` | none: they are of the git tools alone |

The address `/mcp` of the docs server and `checks.mcp` of the health file go with the server.
A key of the MCP server opens nothing at the read interface, and the other way round.

The program `tehas-mcp` is also the proxy that the containers go out through with
`TEHAS_EGRESS=on`. That is not deprecated: it gets a program of its own before 3.0
(tehas-app/tehas-factory#6093).

## Upgrading to 2.0

A host upgrades its factories and the programs that run them together.

A factory moves from 1.4.x to 2.0 with `tehas update`:

1. **Check the settings first.** 2.0 rewrites no setting. Each line of
   `instance.env` is kept, dropped with one warning, or refused with 78, as
   [what 2.0 does with a setting](#what-20-does-with-a-setting) lists.
   `cargo xtask config-check --settings <instance dir>`, run in a checkout
   of the 2.0 release, says which before anyone updates the host. With
   `--env <file>` it reads a file in the form of `~/.config/tehas/env` as
   the host's, where `NAME=<redacted>`, unquoted, counts as set
   ([config-check](/tools-update#before-updating-to-20-check-the-settings)).
   Fix every refused line before the update. Every setting 2.0 refuses was already
   refused by 1.4.0: `RETIRED` holds the same twelve names, and
   `api/renames-1.0.tsv` is unchanged. Every setting that left
   `api/settings-rules.json` since 1.4.0 is dropped with a warning, not
   refused: thirty of its instance settings and two of its host settings,
   `TEHAS_ENERGY` and `TEHAS_ENERGY_URL`, which `~/.config/tehas/env`
   held. `api/settings-1.4.0.txt` lists every setting 1.4.0 accepted, 101
   instance and 10 host settings, and the test
   `every_setting_v1_4_0_accepted_is_kept_or_dropped_with_a_warning_never_refused`
   in `console/core/src/settings/load.rs` holds each to today's load: in
   its table or dropped with a warning, never refused. The names it drops
   are exactly those `IGNORED` holds.
2. **Run `tehas update`.** It stops and removes the units and files of the
   features 2.0 took out of core, and migrates the state store and analytics.
3. **The state store** (`state/tehas.db`) goes from schema 23, 1.4.x's, to
   35 in one run, step by step: 24 adds the answers of `tehas answer`, 25
   keeps a stop's question with its choices, 26 lets a cycle's `how` say
   `reply`, 27 rewrites every `retry-tick` to `reply` and marks a question
   open at the upgrade to be asked again, 28 rewrites `fixer` to
   `millwright` and drops `comment_links` from an approval's input, 29 drops
   the tables of outsource and keeps every other row, 30 rewrites the how
   `label` to `approved`, gives each question the store's own number and
   keeps a withdrawn question with when it was withdrawn instead of deleting
   it, keeps when each history line was written and whether a signal stopped
   the cycle, and gives the store its id (`store` of `tehas api`; the step
   is `STEP_30` in `console/store/src/db.rs`), 31 adds
   `cycle_history.reported`, 1 on every row there, as a report wrote each,
   32 adds the table `links`, empty: the links of a ticket to its
   blueprints, which only a split setup writes, 33 adds
   `questions.body_form`, what a question's sum sums: `rendered` on every
   sum of before, the comment as it was posted with its markers in, which
   the first poll adopts in place as the sum of the question's visible text
   when the comment reads as it was posted, and as no sum when it was
   ticked or edited since, asking nothing again and writing nothing to the
   code host, and 34 adds `approvals.body_form`, what an approval's sum
   sums: NULL on every row of before, and `raw` on each approval a start or
   `tehas start` records after it, a sum of the text as GitHub holds it,
   and 35 adds an approval's proof: the label event and the label it rests
   on, and how far its start used up the issue's label applications. Every
   row of before has no proof, and the check exists now: an approved row
   with no proof starts nothing, and the derived uses and the retry refuse
   rows of no proof. An approval given before the update holds no proof and
   must be given again.
   The analytics' own step at the same update says `offered` where its
   `runs.outcome` said `pr`.
   `tehas state check --json` prints the schema.
4. **Analytics** (`state/analytics.db`) goes from schema 4 to 8 the first
   time it is opened after the update. It keeps every column and row
   except what a step drops: `samples.watts`, `runs.contractor_id`,
   `runs.cost`, `run_roles.cost`, and the views `v_lead`, `v_daily` and
   `v_versions`. In `runs.how`, `retry-tick` becomes `reply` and `fixer`
   becomes `millwright`, and with step 7 `label` becomes `approved`; in
   `runs.outcome`, `pr` becomes `offered` with step 7.
5. **pi-rukas.** A checkout follows pi-rukas's 3.4 line
   (`PI_RUKAS_FOLLOW=release:3.4`). 2.0 needs pi-rukas v0.15.9 or later.
   From 2.1 the sandbox base needs the bundles of pi-rukas, so pi-rukas
   v0.16.11 or later, the first that can build them. 2.1 runs the classic
   driver as the verb `work-classic`, which pi-rukas has from v0.17.0, so its
   sandbox image needs v0.17.0 or later. From 2.4 lean is the only driver, so a
   sandbox image needs v2.2.0 or later.
6. **Build and host steps.** These change nothing a program sees. A host
   that builds tehas without `bootstrap.sh` needs Rust 1.100. When
   `tehas update` ends with a `later:` line that names `bootstrap.sh user`,
   run it as the tehas user. Until then `tehas update --check` says
   `Dependencies: NOT OK`.

The update to 2.0 is supported from 1.4.x only. A host on an older release
updates to the newest 1.4.x first.

## Settings and the knob rule

A ruled setting keeps its name and its meaning through 2.x, and a missing or
malformed value always stops the command with exit 78 before it calls GitHub,
Docker or git. A setting is only added in 2.x, save what [Amended for
2.1](#amended-for-21) changes for 2.1 and [Amended for 2.4](#amended-for-24) for
2.4.

A tuning knob is a setting that sizes or times something: seconds, bytes,
counts, retries, such as `TEHAS_WORK_TIMEOUT` or `TEHAS_MAX_AWAITING`. Its
default may change in a minor release, and the release notes say so. Its name,
its meaning and the values it takes do not change. A setting that turns
something on or off, names a repository, an account or a path, is no knob:
its default stays.

A `TEHAS_*` name the rules do not hold is internal, and an instance that sets
one is not covered by this page.

### What 2.0 does with a setting

2.0 rewrites no setting, in `instance.env` or in `~/.config/tehas/env`. Each
line is one of three:

- **Kept.** Every row of `api/settings-rules.json` not marked
  `"building": true` loads as in 1.4.x. `TEHAS_CODE_HOST` and
  `TEHAS_TICKETS` are new in 2.0 and take `github` alone
  ([Changed in 2.0](#changed-in-20)).
- **Dropped with a warning.** A setting of a feature 2.0 took out of core
  loads, every command warns of it once on standard error, and nothing reads
  it (`IGNORED` in `console/core/src/settings/load.rs`). A 1.4.x instance
  never fails to load for one. Take the line out when it suits you, save the
  one row that names a keep clause:
  - `TEHAS_REVIEW`, `TEHAS_REVIEW_REPO` (the review loop);
  - `TEHAS_ENERGY`, `TEHAS_ENERGY_URL`, `TEHAS_ENERGY_SOURCE_URL` (energy
    use);
  - `TEHAS_WIKI` (the product wiki);
  - `TEHAS_PROTOLAB_URL`, `TEHAS_PROTOLAB_ZIP_URL`, `TEHAS_PROTOLAB_ZIP_HOSTS`,
    `TEHAS_PROTOTYPE_FILE` (the Protolab);
  - `TEHAS_WORK_DESCRIBE`, `TEHAS_WORK_FILES`, `TEHAS_WORK_ZIPS`,
    `TEHAS_WORK_COMMENTS` (a cycle's describe, text files, zips and
    comments);
  - `TEHAS_OUTSOURCE`, `TEHAS_OUTSOURCE_TIMEOUT`, `TEHAS_OUTSOURCE_GRACE`,
    `TEHAS_OUTSOURCE_RETRIES`, `TEHAS_OUTSOURCE_REST`,
    `TEHAS_OUTSOURCE_REPOS`, `TEHAS_OUTSOURCE_CONTRACTORS`,
    `TEHAS_OUTSOURCE_JOIN_TTL`, `TEHAS_OUTSOURCE_PROXY_ADDR`,
    `TEHAS_OUTSOURCE_PROXY_IDLE` (outsource);
  - `TEHAS_MILLWRIGHT_MAX_RETRIES`, `TEHAS_MILLWRIGHT_FEED`,
    `TEHAS_MILLWRIGHT_MAX_FEEDS` (the millwright's grant);
  - `TEHAS_TOP` (the host panel);
  - `TEHAS_SPEC_PIPE` (the spec mark);
  - `TEHAS_CONTROL_ISSUE` (the control issue): one name the instance may not
    drop at once: keep the line until an update has finished without error
    (`state/pause-carried` exists), for the update's carry of a live pause
    reads it once, then take it out;
  - a `prototype=` pair of `TEHAS_ISSUE_TYPES` (the Protolab): the pair is
    dropped and the rest of the value kept.
- **Refused.** The line stops every command with 78 and says what to do:
  - a name an earlier release retired (`RETIRED` in the same file):
    `TEHAS_FIXER_LOGIN`, `TEHAS_FIXER_MAX_RETRIES`,
    `TEHAS_FIXER_MAX_PLAN_ANSWERS`, `TEHAS_CLONES`, `TEHAS_WORK_CPUS`,
    `TEHAS_WORK_MEMORY`, `TEHAS_DISPATCHER`, `TEHAS_THEME`, `TEHAS_LAYOUT`,
    `TEHAS_LOW_GATE`, `TEHAS_LOW_GATE_WAIT`, `TEHAS_PRIORITY_FIELD`;
  - a `setting` row of `api/renames-1.0.tsv`, which names the key that
    replaced it or why it went, save `TEHAS_BOT_LOGIN` with an upstream
    named: the line the factory's manager writes, `<slug>[bot]`, is then
    read, not refused ([adapter-upstream](#adapter-upstream));
  - a value for a setting of a feature still being built, which names the
    feature.

Settings of features removed in 2.0 stay dropped with a warning
(`IGNORED`) through 2.x, never refused (`RETIRED`), so 2.1 can move them
into plugin grants and a 2.0 `instance.env` loads under 2.1 unchanged,
save what [Amended for 2.1](#amended-for-21) changes for 2.1.

## The commands of other parts

`tehas <part> [words]` runs `tehas-<part>` from `PATH`, by
[the rule of the commands page](/tools#the-commands-of-other-parts). Through
2.x:

- a command of tehas wins over a part of the same word;
- `industry`, `kaizen`, `kata`, `monozukuri` and `yokoten` are kept for the
  parts and never become a command of tehas; the list is only added to;
- a part's word is a lowercase letter, then lowercase letters and digits in
  groups joined by one hyphen, at most 32 bytes;
- the part runs in place of tehas with the remaining words as given, no
  settings loaded; its output and its exit status are its own, and are that
  part's contract, not tehas's;
- a word that is no command and no part is exit 64; a part that is found but
  cannot be run is exit 1;
- each release carries, inside its signed tarball, the front at
  `libexec/front/tehas-front`. It exits with a part's status, 0 for its
  usage, 64 for a word no part has, 1 for a part that cannot be run and 141
  when standard output closes;
- each release carries, inside its signed tarball, its default vetted
  entries and its blessed list at `api/plugins-default` and
  `api/plugins-blessed`, so a chain run reads the adapter's default entry
  and the blessed list from a release alone;
- a release publishes its files per architecture: the tarball, its
  `.sha256` and its `.minisig`. Since 2.2 a release carries the packed
  tree twice over, under `tehas-factory-<tag>/` and under the older
  `tehas-<tag>/`, and publishes six files: the two tarballs with their
  `.sha256` and `.minisig`. Amended for
  2.1: from v2.1.0-beta.3 the front and the lists are no longer files of
  their own beside it.

A command tehas adds in 2.x may take a word that is not kept for the parts,
and then wins over a part of that word. A part that wants its word for good
asks for it to be kept.

## Cycle inputs

What a cycle's container is given, as `tehas work` gives it:

- **Variables.** Every `PI_ENSEMBLE_*` variable the host's settings set reaches
  the cycle, but for the settings of pi-rukas's own docker wrapper
  (`PI_ENSEMBLE_IMAGE`, `PI_ENSEMBLE_HOST_ALIASES`,
  `PI_ENSEMBLE_NO_DOCKER_SOCKET`, `PI_ENSEMBLE_NO_SSH`) and the names a cycle
  gives itself whatever the instance says: `PI_ENSEMBLE_EXTRA_IMAGE_DIRS`,
  `PI_ENSEMBLE_HANDOFF_CHANNEL`, `PI_ENSEMBLE_HANDOFF_TIMEOUT_MS`,
  `PI_ENSEMBLE_CYCLE_DEADLINE`, `PI_ENSEMBLE_CYCLE_BUDGET_MS`,
  `PI_ENSEMBLE_VERIFY_CONCURRENCY`, `PI_ENSEMBLE_SPAWN_TIMEOUT_MS` and,
  from 2.4, `PI_ENSEMBLE_LEAN_DIRECT_LAND` and `PI_ENSEMBLE_LEAN_MERGE`
  (`CYCLE_LEAVES_OUT` in `console/core/src/sandbox.rs`). Nothing else of the
  host's environment enters.
- **Capabilities.** An input the image does not list in its `--capabilities`
  answer refuses the cycle with exit 78 and says why in
  `state/cycles/<issue>.refused`.
- **Mounts.** Exactly these eleven, the folder of forge.sock among them as
  [Amended for 2.3](#amended-for-23) adds it, and the twelfth of the table
  only when the cycle is given files. No Docker socket, no SSH key and
  nothing of `~/.config/tehas`:

| Host | In the container |
| --- | --- |
| The cycle's workspace, `~/tehas/work/<name>-<issue>` | Its path inside, read-write |
| The cycle's transcripts, `~/.pi/agent/ensemble-runs/issue-<issue>` | `/home/vscode/.pi/agent/ensemble-runs` |
| `<workspace>.state/cache` | `/home/vscode/.tehas-cache` |
| `<workspace>.state/memory` | `/home/vscode/.vipune` |
| `<workspace>.state/sessions` | `/home/vscode/.pi/agent/sessions` |
| `~/.pi/agent/mcp.json` | `/home/vscode/.pi/agent/mcp.json`, read-only |
| `<workspace>.state/models.json` | `/home/vscode/.pi/agent/models.json`, read-only |
| `~/.pi/agent/settings.json` | `/home/vscode/.pi/agent/settings.json`, read-only |
| `~/tehas/state/adapter-cycle` | `/run/tehas/adapter`, read-only |
| `<workspace>.state/forge`, the folder of the supervisor's socket `forge.sock`, with no token in it | `/run/tehas/forge`, read-only |
| `<workspace>.state/relay` | `/run/tehas/relay` |
| `<workspace>.images`, only when the cycle is given files: with `TEHAS_WORK_IMAGES=1` always, holding the issue's images, a retry's comments and the files a plugin filed for the issue, and with `TEHAS_WORK_IMAGES=0` only for a retry's comments. Each time with its `manifest.json` | The workspace's path inside with `.images` added, read-only, named in `PI_ENSEMBLE_EXTRA_IMAGE_DIRS` |

The `PI_ENSEMBLE_*` names, and what each means, follow pi-rukas while pi-rukas
is 0.x: a name pi-rukas renames is taken under the new name in the release
that follows it, the old name stays accepted through 2.x, and the release
notes say so. The rule itself, which names pass and what
is mounted, is frozen, save what [Amended for 2.3](#amended-for-23) adds. `console/cycle/tests/work_container.rs` pins the mounts and the variables,
and a change to them is a security change.

## analytics.db

`~/tehas/state/analytics.db` is at `user_version` 8. Within it tables and
columns are only added, never renamed, retyped or removed; 2.4 added
`runs.fault_class` and `runs.retry`. A file of schema 4,
from 1.4.x, is migrated to 8 in place as it is opened: it loses
`samples.watts`, `runs.contractor_id`, the two `cost` columns and the three
views, takes the events' words in `runs.how` and `runs.outcome`, and keeps
every row. A new version comes only with a major release.
[Analytics](/analytics) has the schema;
[`tehas analytics copy`](/api#tehas-analytics-copy) is how a program takes a
consistent copy.

## Changed in 2.0

Every change 2.0 makes to what a program, an operator or a plugin sees, once.
Each names its pull request, what changed, its readers, and what an adopter
does after `tehas update`. No old name is kept beside a new one. The readers
are named by role: adopters (who run a factory), people on an issue, the
consumer that runs many factories, the consumer that reads
the analytics copies, Obeya, MCP clients, the end-to-end suite, and plugins.

- **The wizard's chat is gone: `wizard` names no chat of a skill.**
  tehas-app/tehas-factory#4886, 2026-12-13.
  2.1 drops industry's ticket wizard, so the factory keeps no way to it.
  A one off exception to the add only rule, for the wizard's names only.
  The chat hosts of a skill are `assistant`, `plugin` and an annex by its
  name; `wizard` leaves the enum of `chat` and of a skill's `chats` in
  `api/plugin-skills.schema.json`, and no listing names it.
  `tehas plugin skills --chat wizard` is a bad argument (64) that says the
  chat is gone. A skill whose frontmatter still lists `wizard` is not
  refused: `tehas update` keeps the plugin ready, the name is ignored, the
  skill shows in its other chats, and `tehas plugin check` prints a
  `note:` line that says so. The answer and the tolerance are deprecated
  for removal in v3.0, when `wizard` is refused as any word off the chat
  grammar.
  Readers: plugins, the industry UI layer.
  Adopter action: take `wizard` out of each skill's `chats`.

- **`versions.harness` names the program the cycles run in, in place of
  `versions.rukas`.** #4241, 2026-12-07.
  `tehas status --json` carries `versions.harness`: `name` (`pi-rukas`
  today), `version`, `commit`, `image` (the name of the image the sandbox
  runs), `latest` and `behind`, each null when it cannot be read and never
  left out. `versions.rukas` is removed, and so are `checks.rukas` of the
  health file and the `rukas` answer of the MCP `factory_status`: the health
  file says `checks.harness`, with what is pi-rukas's own under
  `checks.harness.detail`, which is not contract, and `factory_status`
  answers `harness` with the six values. The removed names are listed in
  `api/frozen-2.x.txt`. No old name is kept beside the new one.
  Readers: the industry UI layer, the consumer that runs many factories,
  Obeya, MCP clients.
  Adopter action: read `versions.harness`, `checks.harness` and the
  `harness` answer: the old `image` (the commit the image runs) is
  `commit`, `version` and `imageVersion` are `version`, `latest` and
  `targetVersion` are `latest`, `behind` stays, and `image` is now the
  image's name.
- **`running[].since` is null when the start cannot be read (the schema
  now says so).** #4035, 2026-12-02.
  `tehas status --json` printed `running[].since` as null when the health
  file held no start or a null one; a word or a number in its place was
  copied through, which its own schema forbade. It now prints null there
  too. The field stays required, as the rules for 2.x keep an existing
  field, and its type becomes a date-time string or null, the widening
  matching what 2.0 already wrote. A running cycle never disappears and
  the field is never left out. `last.since`, in the same row shape, says
  null the same way.
  Readers: the industry UI layer, the consumer that runs many factories.
  Adopter action: a reader of the field should accept null.
- **The status answer reaches what the dashboard shows of the queue.**
  #3897.
  `tehas status --json` now also answers from the queue's own file beside
  the health file: `queued`, `awaiting`, `stopped` and `completed` with
  their rows (`number`, `title`, `url`, `updatedAt`, and `closedAt` for a
  closed one), the five `links`, and the `noResources` word; and `versions`
  carries `manager` (`name`, `version`) and the name of the image the
  sandbox runs as `rukas.image`. A host with no queue file leaves the lists
  out, as it leaves `previews` out.
  Readers: the industry UI layer, the consumer that runs many factories.
  Adopter action: none.
- **`tehas answer`, a question answered for a person.**
  #2794, #2808, #2813.
  `tehas answer <issue> <choice> --by <login> [--json]`, or
  `tehas answer <issue> --text <file> --by <login> [--json]`, never both,
  answers the question a stopped ticket or a planning session waits on:
  `retry`, `retry-text` or `park` for a stop, `option:<k>`, `update`, `end`
  or `--text` for a planning question. `--by` must be an account of
  `TEHAS_ALLOWED_LABELERS`, or the command stops with 78. `--text -` reads
  the words from standard input, at most 1 MiB. The object is
  `api/answer.schema.json`, the feature word `answer`.
  Readers: the consumer that runs many factories, Obeya, the end-to-end
  suite.
  Adopter action: a program that answered for a person by ticking a box
  calls `tehas answer`.
- **`tehas question`, the question an issue waits on.**
  #2830, #2929.
  `tehas question <issue> [--json]` prints the question and its choices, each
  in the words `tehas answer` takes. The object is
  `api/question.schema.json`, the feature word `question`. `question.comment`
  is the id of the comment on the issue that asked the question, left out
  when the store has no comment for it and never null. With no issue it
  lists the question each issue waits on, and with `--after <id>` every
  question after that number, answered and withdrawn ones too: the object is
  `api/questions.schema.json`, the feature word `questions`.
  Readers: the consumer that runs many factories, Obeya, the end-to-end
  suite.
  Adopter action: none.
- **Questions are answered in words; no tick changes anything.**
  #2843.
  A stop's comment and a planning question list their choices as plain
  lines and ask a reply: a stop's by the word of a choice it offers, a
  planning question's by an option's number, `end`, or the person's own
  words. A ticked box does nothing, and tehas says nothing of it.
  Readers: people on an issue, the consumer that runs many factories.
  Adopter action: answer by a reply from an allowed account or through
  `tehas answer`. A program that ticked boxes moves to `tehas answer` and
  reads the choices with `tehas question`.
- **A stop that offers no retry asks nothing.**
  #2843.
  Its comment says to split the issue or edit the body, and its hold's
  `held.clear` says "edit the body, or split the issue with `tehas:plan`".
  A park's hold says "edit the body, or reply to the park comment with the
  word of one of its retries".
  Readers: people on an issue, readers of `tehas status` and
  `tehas blockers`, the consumer that runs many factories, which shows
  `held.clear` and does not parse it.
  Adopter action: none.
- **A retry a reply asked for is `how: reply`; `retry-tick` is gone.**
  #2843, #2867.
  `reply` is the `how` of a retry a person's reply asked for, and `answer`
  is only for `tehas answer`. Every stored `retry-tick` becomes `reply`: in
  the state store at schema 27, in `runs.how` of analytics at each open.
  `tehas history`, `tehas export`, the MCP tool `factory_sessions` (its
  `how` filter) and the approval record take `retry-tick` no more.
  Readers: the consumer that runs many factories, the consumer that reads
  the analytics copies, MCP clients, the end-to-end suite.
  Adopter action: a program that filters or counts runs by `retry-tick`
  reads `reply`.
- **A question open at the upgrade is asked again.**
  #2867.
  The first poll after the update posts it once more in 2.0's words, adds a
  line to the old comment that links the new one, and records the new
  one's choices. A stop of before 2.0 that offered no retry is not asked
  again.
  Readers: people on an issue, the consumer that runs many factories
  (`tehas question` lists the new choices).
  Adopter action: none.
- **The millwright's old name, the fixer, is gone.**
  #2889.
  A cycle's `how` never says `fixer`, and a planning note never
  `fixer-refused`: the state store at schema 28 writes `millwright` and
  `millwright-refused` in their place. The approval record given to a cycle
  says `how: "millwright"`, and a cycle refuses one that says `fixer`.
  Analytics rewrites `fixer` to `millwright` in `runs.how` at each open, and
  `factory_sessions` answers `millwright`. The dispatcher's log and its
  comments name the millwright. `millwright` of `tehas api --json` is
  unchanged.
  Readers: the consumer that runs many factories, where it reads a cycle's
  record, the consumer that reads the analytics copies, MCP clients, the
  end-to-end suite.
  Adopter action: a program that reads `fixer` reads `millwright`.
- **The Protolab is removed.**
  #2877.
  Gone: the verb `protolab` of tehasbot, `tehas-protolab.timer` and
  `tehas-protolab.service`, `live/protolab.json`, `~/tehas/protolab`,
  the command `prototype file` of tehas, the page `/tools-protolab`, the keys
  `protolab-zip-url` and `prototype-file` of `flags` in `tehas api --json`,
  and `prototypes` in `tehas status --json`. Its settings are dropped with a
  warning. What stays for the lab plugin is listed under
  [plugins](#plugins).
  Readers: adopters, the consumer that runs many factories, the end-to-end
  suite, plugins, and parts whose skills tell people to attach
  `prototype.zip` and apply `tehas:prototype`.
  Adopter action: `tehas update` removes the units, the directory,
  `live/protolab.json` and `logs/protolab.log`. Take
  `TEHAS_PROTOLAB_URL`, `TEHAS_PROTOLAB_ZIP_URL`, `TEHAS_PROTOLAB_ZIP_HOSTS`
  and `TEHAS_PROTOTYPE_FILE` out of `instance.env`.
- **An item is served at `item-<n>.<domain>`.**
  #2877.
  The kept store of an item's files is served by the edge router from
  `~/tehas/items` at `item-<n>.<domain>`, where the Protolab used
  `lab-<n>.<domain>`.
  Readers: adopters with an edge domain.
  Adopter action: a DNS name `lab-<n>.<domain>` becomes
  `item-<n>.<domain>`; a proxy in front of the host can drop `lab` from the
  names it sends to the edge router.
- **The first stage is Idea.**
  #2877.
  A ticket's line on the factory floor reads Idea, In line, Building,
  Review, Stopped, Shipped. Idea is an open ticket that is not in line: it
  carries none of `tehas:ready`, `tehas:running`, `tehas:awaiting-merge` and
  `needs-human-attention`, and is not closed. Nothing on the pages is called
  Prototype.
  Readers: people on the dashboard, the consumer that runs many factories
  where it shows a ticket's stage.
  Adopter action: none.
- **The review loop leaves core.**
  #2857.
  Gone: the verb `review` of tehasbot, `tehas-review.service` and
  `tehas-review.timer`, the key `review` of `flags` in `tehas api --json`,
  and the review's sandbox kind with its argument list, so a container can
  be started in one way fewer. `TEHAS_REVIEW` and `TEHAS_REVIEW_REPO` are
  dropped with a warning. It is to return as a plugin. No release runs it yet.
  Readers: adopters, the consumer that runs many factories (`flags`), the
  end-to-end suite, plugins.
  Adopter action: `tehas update` removes the units. Take the two settings
  out of `instance.env`.
- **The product wiki leaves core.**
  #2862.
  It was still being built. Gone: the command `wiki` of tehas and the verb
  `wiki` of tehasbot, the `/wiki` page and the dashboard's link,
  `live/wiki.json`, `tehas-wiki.service`, `tehas-wiki.timer`, `tehas-wiki.path`, `tehas-wiki-status.service` and
  `tehas-wiki-status.timer`, the sandbox kind `wiki` and the key `wiki` of
  `flags`. `TEHAS_WIKI` is dropped with a warning. It is to return as a plugin.
  No release runs it yet.
  Readers: adopters, the consumer that runs many factories (`flags`), the
  end-to-end suite, plugins.
  Adopter action: `tehas update` removes the units. Take `TEHAS_WIKI` out of
  `instance.env`. `~/tehas/wiki` is left in place and read by nothing.
- **Energy use leaves core.**
  #2864.
  Gone: the verb `energy` of tehasbot, `tehas-energy.service`, `live/energy.json`, the
  energy section and live meter of the factory floor, the business page's
  live strip, `energy` in `tehas top` and `live/top.json`, and the `energy`
  object of the MCP tool `factory_stats`. `TEHAS_ENERGY`,
  `TEHAS_ENERGY_URL` and `TEHAS_ENERGY_SOURCE_URL` are dropped with a
  warning. Core makes no mesh feed for a plugin to read.
  Readers: adopters, the consumer that runs many factories, MCP clients,
  plugins.
  Adopter action: `tehas update` removes the unit and `live/energy.json`.
  Take the three settings out of `instance.env` and `~/.config/tehas/env`.
  A program that stops `tehas-energy.service` when it adopts a factory, or
  starts it when it creates or restores one, drops the unit from both
  lists.
- **The business page leaves core.**
  #2904.
  Gone: the page at `/business`, `fun/business.html`, `business-view.js`,
  `business.css` and `mode.js`. The front page `/` is the factory floor in
  both designs, as `/floor` is; `TEHAS_DESIGN=beesknees26` draws it in the
  beesknees26 theme. `TEHAS_DESIGN` keeps both values until
  [2.4](#amended-for-24). The rules other pages
  pick from `business.css` by selector, the base, the top bar, the mark, the
  panels and the foot, are in `fun/pages.css`, the same 17 rules with the same
  text. The page's Planning column went with it: the floor has none. It
  is to return as the plugin `business` over `live:`. No release runs it yet.
  Readers: adopters, visitors with a link to `/business`, Obeya and
  industry's workshop (they take `pages.css` in place of `business.css`),
  plugins.
  Adopter action: none. `/` shows the factory floor; a link to `/business`
  answers 404.
- **analytics.db is at schema 7.**
  #2869, #2886, #2911.
  The migration drops `samples.watts`, which nothing writes since energy
  use left core, and `runs.contractor_id`, which no release wrote a value
  in, and keeps every other column and row. Step 7 rewrites the how
  `label` to `approved` and the end `pr` to `offered`, and the view
  `v_versions` names `pr_share` `change_share`. A file of schema 4, 5 or 6
  is migrated in place. `tehas analytics copy --json` reports schema 7.
  Readers: the consumer that reads the analytics copies.
  Adopter action: a program that reads the copies pins `user_version` 7 and
  `console/analytics/src/schema.pinned` of this release.
- **A cycle is given the issue's images alone.**
  #2875, #2888.
  Describe, the text files an issue links, unpacked zips and the
  attachments of comments leave core. `TEHAS_WORK_DESCRIBE`,
  `TEHAS_WORK_FILES`, `TEHAS_WORK_ZIPS` and `TEHAS_WORK_COMMENTS` are dropped
  with a warning. The approval record no longer carries `comment_links`:
  the state store refuses the key on a new approval, and an approval stored
  before 2.0 that holds it loads with the key ignored; the step to schema 28
  removes it from stored approvals. `tehas dev --issue` needs `TEHAS_WORK_IMAGES=on`. The four are to return as
  the `given` plugin. No release runs it yet.
  Readers: adopters, plugins, readers of the approval record, among them
  the consumer that runs many factories.
  Adopter action: take the four settings out of the instance. A program
  that writes an approval record leaves out `comment_links`. An instance
  that set `TEHAS_WORK_FILES=on` without `TEHAS_WORK_IMAGES=on` now gives a
  cycle no directory unless a retry has comments.
- **The settings of a removed feature load, warn once and are dropped.**
  #2846.
  A 1.4.x instance never fails to load for a setting of a feature 2.0 took
  out of core; the list is under
  [what 2.0 does with a setting](#what-20-does-with-a-setting).
  Readers: adopters, the consumer that runs many factories where it writes
  an instance's settings.
  Adopter action: take the lines out when it suits you.
- **`cargo xtask config-check`, the settings checked before the update.**
  #2885, #2949.
  `cargo xtask config-check --settings <instance dir>`, in a checkout of the
  release, runs on an instance directory the checks `tehas update` runs on
  the settings before it installs. It prints `dropped <NAME>: <reason>` for
  each setting 2.0 drops, the reason of `TEHAS_CONTROL_ISSUE` carrying the
  keep-the-line clause, and `fail <NAME>: <why>` for each finding, then
  `pass` or `fail`, and exits 0 or 78. It reads only the instance directory:
  not `~/.config/tehas/env`, no GitHub, Docker or git, and it writes
  nothing. `--env <file>` gives it a file in the form of
  `~/.config/tehas/env` to stand for the host's, so a model key that
  `models.json` names can be set. A line `NAME=<redacted>`, unquoted, counts
  as set with its value unchecked; any other value is checked, and a
  malformed file or a name the host's file may not set fails with 78.
  It prints names, never a value.
  Readers: adopters, the consumer that runs many factories where it keeps
  an instance's settings.
  Adopter action: run it before the update, and again after each fix,
  until it passes.
- **Outsource is removed, with the model proxy and the contractor.**
  #2886.
  It was still being built: no release could turn it on. Gone: the command
  `outsource` of tehas and the verb `outsource-proxy` of tehasbot, the
  programs `tehas-proxy` and `tehas-contractor`,
  `tehas-outsource-proxy.service`, the key `outsource` of `flags` in
  `tehas api --json`, `contractors` in `tehas status --json` with the sample
  `api/status.outsourced.json`, the MCP tool `factory_contractors`,
  `live/contractors.json`, and the vipune stand-in of the sandbox image. Its
  ten settings are dropped with a warning. The state store's step to 29
  drops its tables, and analytics 6 drops `runs.contractor_id`. The port
  methods `Identity::token` and `Identity::token_over` stay under the freeze
  of the ports. The GitHub adapter of 2.0 answers `Refused(Unsupported)`.
  Readers: adopters, the consumer that runs many factories, the consumer
  that reads the analytics copies, MCP clients, the end-to-end suite.
  Adopter action: run `tehas update`, which stops and removes
  `tehas-outsource-proxy.service` and removes `libexec/tehas-proxy`,
  `libexec/tehas-contractor`, `live/contractors.json` and
  `sandbox/vipune-shim`. Then take any `TEHAS_OUTSOURCE` and
  `TEHAS_OUTSOURCE_*` lines out of `instance.env`.
- **The All hands label is removed.**
  #2881.
  `tehas:all-hands` on any issue is no longer read, and
  `tehas labels` no longer creates it. `tehas status` prints no `all-hands`
  line; `tehas status --json`, `live/status.json` and `checks` of the health
  file have no `allHands`; the dashboard shows no "all hands" mark.
  `features` in `tehas api --json` no longer lists `all-hands`.
  Readers: the consumer that runs many factories, Obeya, the end-to-end
  suite, plugins.
  Adopter action: none. A `tehas:all-hands` label left on an issue does
  nothing; delete it on GitHub if you like, and remove
  `~/tehas/state/all-hands.ignored` where an earlier version wrote it. A
  program that read `allHands` or checked `features` for `all-hands` finds
  them gone.
- **The control issue is removed; pause is the host flag alone.**
  `TEHAS_CONTROL_ISSUE` is no longer read: a line of it loads with a
  warning and is dropped. `tehas:pause` on any issue no longer pauses,
  and `tehas labels` no longer creates it. `tehas pause` and `tehas
  resume` are the one switch; `tehas resume` calls no GitHub. `tehas
  setup` makes no control issue: `--control-issue` is accepted and ignored,
  and the flag goes in 3.0. The poll
  no longer reads the control issue, which saves two GitHub calls each
  poll, and the issue is no longer exempt from work: a `tehas:ready` on
  it starts it as any issue, tidy no longer leaves it out, and a
  pull request that closes it refreshes as any pull. `tehas status
  --json` keeps `paused.label` false through 2.x (read `paused.local`; the
  name goes in 3.0), the `pause` object of `live/status.json` is the flag
  alone, the health file's checks no longer carry `pause.label` or
  `pause.lifted`, and `tehas status`
  prints no `pause     label:` line and no "paused by tehas:pause on the
  control issue". The start code `control-issue` is not given from 2.0,
  reserved, and removed from the manual in 3.0.
  The tickets port keeps `BoardAsk.control` and `Act::Pause` for the 2.0
  port freeze; core does not use them.
  Readers: adopters, the consumer that runs many factories, MCP clients,
  the end-to-end suite.
  Adopter action: `tehas update` carries a live `tehas:pause` on the old
  control issue to the host flag once and says so; `tehas resume` lifts
  it. tehas does not edit an instance's settings: keep the
  `TEHAS_CONTROL_ISSUE` line until an update has finished without error
  (`state/pause-carried` exists), for the update's carry of a live pause
  reads it once, then a person takes the line out of `instance.env`, the
  operator of an instance themselves. After that update has finished
  without error (`state/pause-carried` exists), close the old control
  issue and delete the `tehas:pause` label on GitHub if you like: an open
  control issue is now an ordinary issue. A program that read `paused.label`
  from `tehas status --json` reads `paused.local`.
- **`host/markers.tsv`, and the word of each label in `host/labels.tsv`.**
  #2901, #2907.
  `host/markers.tsv` is new: one row per kind of marker, the machine-read
  notes tehas writes inside a comment or a body, with its open text, its
  close text for a block, and its fields and their types. It adds the text
  of two markers new in 2.0, `tehas:ticket-of` and `tehas:link`, which
  nothing writes yet. A marker with a field missing, repeated, out of order
  or not of its row, or a value outside its type, reads as unreadable and
  is never acted on. No program reads the file at run time: the adapters
  compile it in. Each row of `host/labels.tsv` now has a fourth field, the
  word of the ports the label is, such as `Act::Approve` or
  `State::Running`; `tehas labels` checks it and makes the labels as
  before.
  Readers: the consumer that runs many factories, which reads tehas's
  markers and takes the table with the ports at the tag, and any program
  that splits `host/labels.tsv` by its fields.
  Adopter action: none. A program that reads `host/labels.tsv` takes its
  first three fields as before and the fourth as the label's word.
- **The `tehas:prototype` label and the `prototype` kind are removed.**
  #2899.
  `tehas labels` no longer makes or pins `tehas:prototype`, and nothing
  reads it. `TEHAS_ISSUE_TYPES` maps only `improvement`; a `prototype=`
  pair loads, warns once and is dropped. Neither `tehas update` nor
  `tehas setup` deletes the label from a repository: where it is still
  there it does nothing. A ticket not yet in line is still an Idea.
  Readers: adopters, the consumer that runs many factories, whose queue
  holds the label as a constant and which may write the pair, parts that
  tell people to apply the label, the end-to-end suite (one label fewer).
  Adopter action: take any `prototype=` pair out of `TEHAS_ISSUE_TYPES` in
  `instance.env`. Delete the `tehas:prototype` label from the product
  repository, or leave it.
- **The millwright's grant is removed; `tehas start` is the one way a
  program starts work for a person.**
  #2894.
  The bot's `tehas:ready` no longer starts a cycle again on an issue a
  person approved before, and the feed no longer starts an issue a person
  wrote: the poll takes the label off as it does an outsider's. The
  millwright still answers planning questions in a session a person
  started, asks for a finish on a person's approval of the text as it is,
  and starts an epic's sub-issues under `TEHAS_MILLWRIGHT_EPICS=on` when it
  is a second app (`TEHAS_MILLWRIGHT_APP`). Its
  `action=retry` and `action=change` comments do nothing; `action=answer`
  and `action=finish` work as before. `TEHAS_MILLWRIGHT_MAX_RETRIES`,
  `TEHAS_MILLWRIGHT_FEED` and `TEHAS_MILLWRIGHT_MAX_FEEDS` are dropped with a
  warning. `features` in `tehas api --json` no longer lists
  `millwright-grant`. The store's approval views no longer give
  `millwright_starts`, `fixer_starts` or `park_lifted`.
  Readers: the consumer that runs many factories, Obeya, the end-to-end
  suite, plugins.
  Adopter action: take the three settings out of `instance.env` if it sets
  them. A program that applied `tehas:ready` as the millwright to start or
  retry work for a person runs `tehas start` for a signed-in person
  instead; one that checks `features` for `millwright-grant` finds it gone.
  A host with `TEHAS_MILLWRIGHT_EPICS=on` and no `TEHAS_MILLWRIGHT_APP` sets
  it to a second app's login, or the bot's labels on an epic's parts start
  nothing.
- **Four work-run ends move.**
  #2903.
  One function, `tehas_core::outcome::end`, decides a work run's end, and
  four ends change: a run `tehas stop` stopped ends `stopped` and a lost
  run `failed`, both `parked` before; a parked run that claimed `merged`,
  and a parked `closed` or `interrupted` run, end by the later rows
  (`handoff`, `failed` or `parked`), not `merged` or `stopped`. A parked
  run never ends `merged`, `stopped` or `pr`. Runs recorded before the
  update keep their outcome. The words are the same.
  Readers: the consumer that reads the analytics copies (counts of
  `runs.outcome`, the report's `runs`), the consumer that runs many
  factories, MCP clients (the counts of `factory_sessions`,
  `factory_outcomes` and `factory_stats`).
  Adopter action: a program that compares counts of `runs.outcome` across
  the update allows for the four moves: runs that counted as `parked` now
  count as `stopped` or `failed`, and parked runs that counted as `merged`
  or `stopped` now count as `handoff`, `failed` or `parked`.
- **The host panel leaves core.**
  #2898.
  Gone: the verb `top` of tehasbot, `tehas-top.service` and `live/top.json`,
  and with them the Host section, menu link and head chip of the factory
  floor and the host section of the plain dashboard. `tehas top` in a
  terminal stays as it was until 2.4. `TEHAS_TOP` is dropped with a warning.
  Core makes no host feed for a plugin to read.
  Readers: adopters, people on the factory's pages, the consumer that runs
  many factories, which provisions `tehas-top.service`.
  Adopter action: run `tehas update`, which stops and removes
  `tehas-top.service` and the last `live/top.json`, then take `TEHAS_TOP` out
  of `instance.env`. A program that provisions `tehas-top.service` drops it.
- **Panels leave core; the dock stays.**
  #2900.
  Gone: the command `panel` of tehas, `live/panels.json` and
  `/panels.json` on the docs server, and the feature word `panels` in
  `tehas api --json`. The dock stays and is renamed: `host/fun/panels.js`
  and `panels.css` are `host/fun/dock.js` and `dock.css`, the page's
  global `TEHAS_PANELS` is `TEHAS_DOCK`, and the classes `panel-*` are
  `dock-*`. A plugin granted only v1's `view` is listed in the plugins
  menu in place of a panel `p-<name>`. Outside pages are to return as the plugin `panels`. No release runs it yet.
  The label prefix `tehas:p-` is the plugins' too
  ([the rules for 2.x](#the-rules-for-2x)).
  Readers: the consumer that runs many factories, Obeya (it vendors
  `host/fun` and the dock, so the file and global renames reach it),
  plugins.
  Adopter action: `tehas update` removes the last `live/panels.json`.
  Leave `~/tehas/state/panels.json` in place: 2.0 no longer reads it, and
  the `panels` plugin is to migrate its pages into its grant.
- **The state store is at schema 35.**
  #2794, #2830, #2843, #2867, #2889, #2886, #2911, #2926, #3164, #3767.
  The steps 24 to 35 are listed under [Upgrading to 2.0](#upgrading-to-20).
  `tehas state check --json` prints `schema` 35, and `rows` counts the new
  tables `answers` and `links` and no longer the tables of outsource. Later 2.x releases
  migrate the store forward by numbered steps in the same way, so a new
  table in 2.1 is an ordinary step.
  Readers: `tehas update`, readers of `tehas state check` and of a state
  copy, the end-to-end suite.
  Adopter action: `tehas update` migrates the store; then approve again
  each issue to be worked: an approval of before holds no proof and
  starts nothing.
- **Labels starting `tehas:p-` belong to plugin phases.**
  #2930.
  No core label takes the prefix. 2.0 neither writes nor reads them: the
  dispatcher, the tidy and `tehas labels` leave a `tehas:p-` label as it
  is, and it authorises nothing. In 2.x tehas may write them, for display
  only, as [the rules for 2.x](#the-rules-for-2x) say.
  Readers: plugins, adopters, the consumer that runs many factories.
  Adopter action: none.
- **The flow may gain states, and no plugin removes approval or the merge.**
  #2930.
  The states of the status flow and a held ticket's `why` may gain values
  in 2.x, plugin phases among them, and a reader treats an unknown one as
  unknown. A plugin may add phases and skip or hide an optional one under a
  grant shown in review, but no plugin can remove approval or the human
  merge ([plugins](#plugins)).
  Readers: plugins, adopters, the consumer that runs many factories.
  Adopter action: none. A program that reads the flow's states or a `why`
  treats a value it does not know as unknown.
- **The spec mark goes.** #2892. The building feature `spec-pipe` is
  removed. A `Spec:` line in an issue body is plain text, no pull request
  is checked for a spec block, the key `spec-pipe` leaves `flags`, and
  `TEHAS_SPEC_PIPE` is dropped with a warning. Lean's `pi-spec v1` block
  stays.
  Readers: adopters, the consumer that runs many factories (`flags`).
  Adopter action: take `TEHAS_SPEC_PIPE` out of `instance.env`.
- **The how `label` is `approved`, the end `pr` is `offered`, and a
  question has the store's number.** #2911.
  A cycle started by an approval has the `how` `approved`, no longer
  `label`: in `tehas history`, `tehas export`, the approval record,
  `libexec/store approval-record --how` and `history-show --how`, and the
  MCP tool `factory_sessions`, which take `approved` and no longer `label`.
  The end word `pr` is `offered` in analytics, the stats report's `runs`
  and the MCP tools `factory_stats`, `factory_sessions` and
  `factory_outcomes`, as under analytics.db's schema 7 above.
  `id` in `tehas question --json` and `question.id` in `tehas answer --json`
  are the state store's own number, given in order and never reused, not
  the comment's id. No old word is kept as an alias.
  Readers: the consumer that runs many factories, the consumer that reads
  the analytics copies, MCP clients, the end-to-end suite, plugins.
  Adopter action: a program that reads or filters `how` by `label` reads
  `approved`; one that kept a question's `id` as a comment id keys it as
  the store's number.
- **Every start has its line in the history.** #2926.
  A start the cycle refused writes a work line with the outcome `refused`
  and the exit status its unit left, `tehas stop` one with `stopped`, and a
  cycle that died without a word one with `lost`, ended when it was last
  heard from; 1.x wrote these three only to the short list of ends the
  dashboard shows. The poll ends a lost cycle too, through the store's
  `cycle-end --lost`, once its lock is free and it has not been heard from
  for two minutes. A work line may have no `status`; one written after its
  end has `recorded`, and `--after` lists it once, in the order the lines
  were written; one a signal stopped has `signalled: true`. The 50 lines
  kept per issue are the newest written, not the newest ended. The record
  of an approval reads only the lines a report wrote, so these lines move
  no refresh base, refresh count or easy merge. `tehas stop` says the
  record was already ended, and how, when the poll ended it as lost first.
  Readers: the consumer that runs many factories (`tehas history` and
  `tehas export`), the end-to-end suite.
  Adopter action: a program that reads `tehas history` or `tehas export`
  takes a line for each refused, stopped and lost start and a work line
  with no `status`; one that counts runs from the history counts them; one
  that keys lines on their cursor reads `recorded` on a lost line and takes
  it in the order it was written.
- **The cycle id, its end and its change are in the factory API.** #2932.
  `tehas api --json` prints `store`, the id of the factory's state store,
  and `features` gains `cycle-ids`. `tehas status --json` prints on each
  running cycle `cycle`, the cycle id `<issue>-<attempt>` such as `12-3`,
  with `how` and `by`, and the health file's cycles carry `attempt`, `how`
  and `by`; `since` is the second the cycle's history line prints as
  `started`. `tehas history --json` and `tehas export` print on every work
  line `cycle`, `end` (one of `offered`, `merged`, `handoff`, `parked`,
  `failed`, `refused`, `stopped`), `change` (the pull request's number,
  beside its address in `pr`) and always `started`: a line the store holds
  no start for started when it ended. `tehas state pack`, `unpack` and
  `load` keep the store's id and its attempts, so a moved factory never
  gives a cycle id twice.
  Readers: the consumer that runs many factories, the consumer that reads
  the analytics copies (`end` says the words of `runs.outcome`), MCP
  clients, the end-to-end suite.
  Adopter action: none. A program that reads many factories keys a cycle
  on `cycle` with the factory and its `store`, and decides on `end` in
  place of `outcome`, once `features` lists `cycle-ids`.
- **A limit has the time it was set.** #2925.
  `tehas limit --json`, and the `limit` of `tehas drain --json`, print
  `set`, when the limit was written, kept in `state/limit.json`. Setting
  the same limit again (the same `cycles`, `plan` and `reason`, whatever
  its expiry) keeps it; another limit takes the time it is written at, the
  next second when one was written in the same second; after
  `tehas limit clear` there is none. A limit set before the update prints
  no `set` until it changes. `tehas limit set` takes `--json` and then
  prints that object in place of its words.
  Readers: the consumer that runs many factories, any program that checks
  the two objects against a closed copy of their schemas.
  Adopter action: none.
- **The events have their schemas, and the kit raises them on a page.**
  #2936.
  In `api/`: `events.txt`, the names; `event.schema.json`, the envelope
  with `when`; `event-page.schema.json`, the envelope a page takes;
  `event-<name>.schema.json` with a `.full.json` and a `.bare.json` sample
  per name; `event-cycle-started-before.schema.json`, the ask of the start
  gate, and `gate-answer.schema.json`, `{"api": 1, "answer": "allow" |
  "refuse", "why": "..."}`, why at most 140 characters, both for 2.1. The
  kit gains `events.js`: `raise(envelope)` dispatches an event on a page
  as `tehas:<event>`, such as `tehas:cycle.ended` ([Events](/api#events)).
  Which events 2.0 raises is in the next two entries.
  Readers: the consumer that runs many factories, Obeya, plugins, the
  end-to-end suite.
  Adopter action: none. A page that shows many factories may raise the
  events it builds from its own stream with `events.js`.
- **A cycle raises its events.** #2937, #2940.
  `tehas-cycle` raises `cycle.started` once a start is on record, and after
  the report `cycle.parked` (a parked line), `question.asked` (a park's
  question), `cycle.ended` and `change.offered` (a line that names a change,
  was not signalled, and did not end `refused` or `merged`), in that order.
  Each payload is built from what the state store holds after the record,
  so it is what `tehas status`, `tehas history` and `tehas question` then
  print. The cycle's log has one line per event: `event` and the envelope as
  JSON. Nothing is pushed to another program. `features` in
  `tehas api --json` gains `events`. The plugins' hook after a cycle is
  asked by a listener of `change.offered`, the plugins' bridge, in place of
  the cycle's own call; its request and the hook's `/run/context.json` carry
  the envelope as `event` (plugins stay off in 2.0). The end of a start is
  raised by the process that wrote its line (T11.9, #2940): the cycle for a
  start it refused before its runner and for an open record its start
  ended as lost, `tehas stop` for a record it ended, and the poll for a
  cycle it ended as lost. One that finds the line written raises nothing,
  so a late report, stop or poll raises no second end. The poll raises
  `question.asked` for each question it records, a planning turn's, one
  asked again and a park's question a start puts back. Each end and each
  question is raised at most once: a writer whose store answer was lost
  raises nothing, and a consumer reads `tehas history` and `tehas question
  --after`, the record, for what it missed. `tehas stop` writes its event
  lines to `logs/dispatch.log`.
  A line that ends `refused` by its exit status alone (64, 78 and the
  rest) is not offered, where the 1.x hook asked on it. `repeat` on a line of
  `tehas history --json` is counted over every line the store keeps,
  before `--after` takes its page, so a page shows the same count as the
  whole history and as the event.
  Readers: the consumer that runs many factories, the end-to-end suite,
  plugins.
  Adopter action: none. A program that reads a cycle's log, or
  `logs/dispatch.log`, sees the `event` lines.
- **The four other events are raised.** T11.9, spec
  `docs/specs/2026-11-22-events.md`; the raisers are
  `console/core/src/raise.rs` with the commands that record each fact.
  `tehas limit set`, `tehas limit clear` and `tehas drain` raise
  `factory.limit-changed` of the write that wrote another limit: the same
  limit set again and a renewal that only moved `until` keep their `set`
  and raise nothing, and a clear of a limit that was there raises the
  change keyed on `observed`, with the state `none`; the write's line
  goes to `logs/dispatch.log`. `tehas-dispatch` raises `ticket.acted` of
  the act of an allowed account once the issue is taken for it: that of
  the approval that starts a cycle by the start whose claim took the
  issue, that of the start of a planning session asked by `tehas:plan` or
  `tehas:refine` by the turn whose mark took it (the poll's own refine is
  the factory asking, not a person, and raises nothing), and that of a
  person's finish ask once its label came off. A claim or a mark that
  fails raises nothing, and the next poll raises the act. Each is keyed on
  the moment the account's label event names, the same moment
  `tehas start` wrote beside the record.
  `tehas-dispatch` raises `ticket.closed` of a close its write landed,
  the close of a planning issue that was replaced, keyed on the site's
  own time of it; a close the site did not answer is raised by the poll
  that later reads the ticket closed and settles the row, of the time
  that read reads, and a site that names no time of a close leaves it
  unraised. `tehas-cycle` raises `change.merged` of the
  history line its report ended `merged` and did not park, of the site's
  own time of the merge, asked of the code-host port once for the merged
  line: when the port answers nothing, or the read fails, the event
  carries the line's own end instead. tehas does not
  merge changes itself, a person does, and the report's line is the
  record of the merge; a line that says `merged` while the bot lists no
  merged pull request for the issue parks and raises nothing. A change
  merged after its cycle ended `offered` is not raised in 2.0: no cycle
  line ends `merged` for it, and no other process raises the fact. The
  payloads are built from what the state store then holds, so each is
  what its witness then prints. Each is raised once, by the process that
  proved the fact, keyed on the limit's `set`, on `<ticket>@<act>@<at>`
  of the act, on `<ticket>@<at>` of the close, and on the change's number
  of the merge.
  Readers: the consumer that runs many factories, MCP clients, the
  end-to-end suite, plugins.
  Adopter action: none. `tehas limit` and `tehas drain` write their event
  lines to `logs/dispatch.log`, beside the dispatcher's and `tehas
  stop`'s.
- **The event subjects `plugin-<name>` and `annex-<name>` are reserved.**
  #3330.
  `plugin-<name>` belongs to the plugin `<name>` and `annex-<name>` to the
  annex `<name>`, its plant and its plugin. tehas raises no event under
  either in 2.x, and `api/events.txt` never holds one
  ([Events](/api#events)). No name changes today.
  Readers: plugins, the consumer that runs many factories.
  Adopter action: none.
- **The plugin hook is named by its event.** #2939.
  The grant and the ask `hook:after:work` are `hook:after:change.offered`,
  and a manifest's hook `at` is `after:change.offered`, not `after:work`.
  No alias is kept: `hook:after:work` in a manifest or a grants line is
  refused, saying the word is now `hook:after:change.offered`, and so is a
  hook at `after:work`. Every other `hook:` word stays reserved until 2.1.
  `tehas plugin review` lists the grant under its new word. The hook still
  runs on each change a cycle offers for review, as before.
  Readers: plugins.
  Adopter action: a plugin that asks `hook:after:work` asks
  `hook:after:change.offered` and puts its hook at `after:change.offered`;
  a `TEHAS_PLUGIN_GRANTS_<NAME>` line that grants `hook:after:work` grants
  `hook:after:change.offered` for the plugin's commit.
- **The relay's edit is conditional.** #2958. A cycle's `gh issue edit`
  through the relay reads the issue's title and body twice and edits only
  if the reads agree. Otherwise its `gh` exits 1 with one line asking it to
  read the issue again. It guards the moment of the edit, not an earlier
  edit by a person.
  Readers: the agents of a cycle.
- **The relay answers in tehas's words.** #3072. A write the relay makes
  answers the cycle's `gh` with its link, as before. A write GitHub refuses
  or cannot take answers with status 1 and one line of tehas's words
  beginning `tehas: the relay`, naming the reason, never GitHub's own
  error text. A create without both a title and a body, a comment without a
  body or with a title, and an edit with neither are refused before any call.
  An edit of an issue whose body holds a tehas marker is not made: 1.x
  overwrote the marker, and the answer now says why. A create GitHub may
  have taken without answering is looked for first: found, it answers its
  link and the cycle may edit it; not found, it failed; when no read can
  tell, the answer asks the agent to list the cycle's issues before it
  creates one again.
  Readers: the agents of a cycle.
- **The merge is no plugin's grant.** #2943.
  The grant and the ask `merge` are refused with 78, saying the merge is a
  person's and no plugin is granted it in this release, where before they
  were refused as no capability. The merge is a gate whose only policy in
  2.x is a person; a later release may open it behind an explicit owner
  setting. Approval is never removed by a plugin.
  Readers: plugins, the consumer that runs many factories.
  Adopter action: none.
- **A plugin's answer is reserved.** #2943.
  The grant and the ask `answer:<kind>` are refused as reserved for plugins
  v2, for 2.1, where a plugin may answer a question or skip it, one plugin
  per kind, and a person's answer wins. In `api/answer.schema.json`, `how`
  may be `plugin`, with `by` the bot account and an optional `plugin`,
  `{name, commit}`, naming the plugin; `api/answer.plugin.json` is its
  shape. Nothing in 2.0 writes it, and the dispatcher refuses such an
  answer and takes it away: it is never a person's tick or reply.
  Readers: plugins, the consumer that runs many factories.
  Adopter action: none. A program that reads an answer takes `how`
  `plugin` for no person's act.
- **The health check's `github.last` is in tehas's words.** #2954.
  `checks.github.last` in the health check, and the `github` line of
  `tehas status`, name the newest failed GitHub call by a fixed line for its
  kind: `GitHub's rate limit was reached`, `GitHub failed with a server
  error`, `GitHub refused the call`, `GitHub did not answer in time`,
  `GitHub could not be reached`, `GitHub's answer could not be read`, or `a
  call to GitHub failed`. They no longer show the logged line with gh's
  words. The other fields keep their meaning.
  Readers: adopters, the consumer that runs many factories, the end-to-end
  suite.
  Adopter action: a program that read gh's words in `last` reads the fixed
  lines. A line written before the update shows until it leaves the
  ten-minute window.
- **`tehas start`, the preview's notice and `tehas init-product` name a
  failed GitHub call in tehas's words.** #3149. Each error line names what
  failed in its own words, then the kind of failure as one fixed line of the
  ports' outcomes: `not found, or not visible to this actor`, `this actor
  may not do this`, `the budget is spent until later`, `the site failed`,
  and the like. They no longer pass on gh's words or `HTTP <status>`. The
  notice's log lines change from `no such pull request (HTTP 404)` and
  `GitHub refused the call (HTTP 403)` to these.
  Readers: adopters, the end-to-end suite.
  Adopter action: a script that matched gh's words or `HTTP <status>` in
  those lines matches the fixed lines.
- **The poll's unreadable edit history is named in tehas's words.** #3376.
  `ERROR: unreadable edit history of #N` ends with one fixed line of the
  ports' outcomes, such as `the site could not be reached`, not gh's words.
  A body history whose versions do not agree, or that GitHub's answer
  leaves out or names an error at that issue for, holds that issue as
  changed by `unknown`, as a history longer than the poll reads does;
  before, an answer with an error ended the poll. A call that fails, an
  answer that cannot be read, or an error GitHub names no one issue for
  (the repository not found or not visible among them) still ends it.
  Readers: adopters, the end-to-end suite.
  Adopter action: a script that matched gh's words in that line matches the
  fixed lines.
- **`tehas setup`, `tehasbot adapter-token` and `console pins` name a failed
  call in tehas's words.** #3140. An error line of each names what failed
  in its own words, then the kind of failure as one fixed line of the
  ports' outcomes: `not found, or not visible to this actor`, `the
  credential is no longer good`, `this actor may not do this`, `the site
  could not be reached`, `the site failed`, `timed out before sending`, and
  the like. They no longer pass on curl's words or `HTTP <status>`. A 403
  whose rate headers say the budget is spent, or that names a time to wait,
  reads `the budget is spent until later`, not `this actor may not do this`.
  Readers: adopters, the end-to-end suite.
  Adopter action: a script that matched curl's words or `HTTP <status>` in
  those lines matches the fixed lines.
- **The repository is tehas-app/tehas-factory.** #2980. Only the
  repository's name changes: the commands, the crates, the paths, the event
  names and the kit keep theirs. The release repository built into tehas
  (`TEHAS_RELEASE_REPO` of `host/versions.env`), the installer's address and
  the `$id` of every schema in `api/` name `tehas-app/tehas-factory`. The old
  name, `tehas-app/tehas`, is still accepted wherever a repository is named:
  GitHub redirects it until the name is reused. An instance whose
  `TEHAS_RELEASE_REPO` names it loads and updates from it, and `tehas update`
  says `release: the repository tehas-app/tehas is now
  tehas-app/tehas-factory` on each run, `--check` included. A host that
  updates from its checkout (`TEHAS_UPDATE_FROM=git`) whose `origin` names
  it fetches from it as it is, and `tehas update` says the same line with
  `checkout:` in place of `release:`. A 1.4.x host, whose built-in
  repository is the old name, reaches 2.0 through the redirect. The GitHub
  adapter holds the links in its answers to the name GitHub gives with the
  repository's id, so on an instance whose `TEHAS_REPO` names the old name
  the adapter reads and writes its issues, comments and pull requests, and
  finds them in a search, as its own. It does so only for a name with the
  configured owner. A write confirms the repository it is about to
  change: one that is not this project's, its name under another owner,
  is refused as unread, with nothing sent. The remote the adapter gives
  for a push is confirmed the same way: a repository whose name is under
  another owner gets no push remote. The dispatcher's poll, the plugin
  hooks, the preview sweep and the cycle's issue relay still compare a pull
  request's head repository, or a `--repo`, with `TEHAS_REPO` by name: on
  such an instance the factory's own pull request reads as another
  repository's there until `TEHAS_REPO` names the new name.
  Readers: adopters, the consumer that runs many factories, Obeya and
  plugins where they compare a schema's `$id`, the end-to-end suite.
  Adopter action: remove `TEHAS_RELEASE_REPO=tehas-app/tehas` from
  `instance.env` or name `tehas-app/tehas-factory`, and point clones, links
  and a pinned `$id` at the new name before the redirect ends.
- **2.0 is supported from 1.4.x.** #2895. The update to 2.0 is
  supported from 1.4.x only, and a host upgrades its factories and the
  programs that run them together.
  Readers: adopters, the consumer that runs many factories.
  Adopter action: update a host on an older release to the newest 1.4.x
  first.
- **The allowed labellers are matched ignoring ASCII case.** #2962, #3142.
  1.4.x matched a login of `TEHAS_ALLOWED_LABELERS` in exact case. In 2.0
  the dispatcher and the checks of `tehas plan`, `tehas dev`
  and a cycle started by hand match it ignoring ASCII case, as GitHub
  logins are one account in any case, and the checks print the login in
  lower case. The user id check folds case too: every case variant of a
  listed login must carry the id recorded in `state/account-ids`, or it
  does not count.
  Readers: adopters, the end-to-end suite.
  Adopter action: none.
- **`state/account-ids` names each pair's realm.** #3164. A line is
  `<realm> <login> <id>`, the realm `code-host` or `tickets`; 1.x wrote
  `<login> <id>`. 2.0 reads a 1.x line as the code host's, writes every
  line in the new form, and `tehas update` rewrites the file once. Any
  other shape cannot be read: no listed login counts, and `tehas update`
  stops with 78 naming the line and how to fix it. A later 2.x may stop
  reading the 1.x form, never before a release that rewrote the file.
  Readers: adopters and tools that read or write the file by hand, the
  end-to-end suite.
  Adopter action: none; edit the file by hand only in the new form.
- **`tehas labels` reads no installed table, and its output text is not
  contract.** #2962. It makes the labels from the table compiled into the
  console, so a missing or malformed `~/tehas/lib/labels.tsv` no longer
  stops it with 78. It prints `made the tehas labels` once, not a line per
  label, and a label it cannot make is named with the reason. Its exit
  statuses are the contract; the words it prints may change in 2.x.
  Readers: adopters, `tehas update`, `tehas setup` and `install.sh`, which
  read only its status.
  Adopter action: none. A program that read its lines reads its status.
- **`tehasbot refresh --pr N` is not public.** #2895. `tehasbot` is
  internal, every verb of it.
  Readers: adopters, the consumer that runs many factories.
  Adopter action: call `tehas refresh --pr N`.
- **`tehas stop` says a number that is not an issue is not one.** #3039.
  `tehas stop` on a pull request's number, or a number with no issue, that
  has leftovers on this host says `#12 is not an issue; tehas stops only
  issues` and exits 1, where it said the labels could not be read: 1.x
  read a pull request's number as an issue's. With nothing on the host it
  says there is nothing to stop and exits 0, as before.
  Readers: adopters, the consumer that runs many factories, the end-to-end
  suite.
  Adopter action: none. A script that stops by number reads status 1 and
  this line for a number that is not an issue.
- **A pull request's checks hold the newest run of each workflow.** #3179.
  The checks are read with every run on the commit and keep the newest of
  each App, check suite and name, not only of each check name. A workflow
  triggered again on the same commit by another event no longer hides the
  older run's failure: the checks stay failed until the workflow that
  failed is re-run and passes. Two workflows with a job of the same name
  are both counted.
  Readers: adopters, people on a pull request, the end-to-end suite.
  Adopter action: re-run a failed workflow itself, not only another
  trigger of it, for its pull request's checks to pass.
- **A label counts only while its application stands.** #3150.
  A cycle started by hand fetches an issue's images and links only while
  `tehas:ready` is on and an allowed account applied it. A label taken off
  since counts for nobody; 1.4.x counted its newest application, removed
  or not. The approvals already read the application that stands.
  Readers: adopters, people on an issue, the end-to-end suite.
  Adopter action: none.
- **The claim of an issue is three writes.** #3214.
  The dispatcher claims an issue by the `tehas:running` mark, then takes
  off the label it takes the place of, then assigns `TEHAS_ASSIGNEE`: one
  more GitHub request per claim than 1.x's one edit. A poll stopped
  between them leaves the issue marked running, so it is never started
  twice. An assignee login that cannot be resolved is said once in
  `logs/dispatch.log`, and that poll's claims go without one.
  Readers: adopters (the GitHub budget), people on an issue, the
  end-to-end suite.
  Adopter action: none.
- **The plan written onto its issue keeps the issue's markers.** #3223.
  A planning or refine session that writes the plan onto its issue, and
  the "Replaces #n" line on a filed issue, replace the issue's text and
  leave tehas's markers in it where they stand. 1.x replaced the whole
  body, so a restraint marker on the issue was lost with the old text.
  Readers: people on an issue, the end-to-end suite.
  Adopter action: none.
- **A sub-issue of another issue is not moved.** #3202, #3220.
  A refine links its new issue as a part of the original after one read
  of the new issue's parent. A part already under that parent is done
  with nothing sent. A part of another issue, in this repository or in
  another, is never moved: the link fails before any write and the poll
  says so in `logs/dispatch.log`.
  Readers: adopters, people on an issue.
  Adopter action: none.
- **A bot listed in `TEHAS_ALLOWED_LABELERS` no longer counts.** #3204.
  `state/account-ids` keys a GitHub App's bot by its whole login,
  `<slug>[bot]`, and a person or an organisation by its login. The list
  takes logins only, so a bare name there is a person's or an
  organisation's, and the label events of a bot app of that name do not
  count for it, where 1.x folded the bot onto the bare name. The only bot
  that counts is the millwright (the factory's own app, or the one
  `TEHAS_MILLWRIGHT_APP` names). A file that keeps a known bot under a
  bare name alone is not read: the dispatcher exits 78 naming
  `console ids record`, which `tehas update` runs.
  Readers: adopters, the consumer that runs many factories, the end-to-end
  suite.
  Adopter action: a factory that relied on a bot listed bare to approve
  makes it the millwright or takes it off the list. If `tehas update`
  stops because a bare pair holds another id and that pair was the bot,
  run `tehas update --accept-id <slug>[bot]`.
- **tehas's own `gh` writes are sent once.** #2946.
  A rate-limited write that tehas's programs send themselves, the poll's,
  those of `tehasbot status` and the tidy, the console's commands, and the
  cycle's report, hooks, finish and the files it fetches, fails at once:
  the host's gh shim no longer sends it again after a minute. The cycle's
  calls under `timeout`, the container's `gh`, the relay's calls for it and
  a `gh` an operator runs on the host keep the retry.
  Readers: adopters, the end-to-end suite.
  Adopter action: none.
- **A rate-limited read holds its budget a minute, at most an hour.**
  #3378, #3398. A rate limit that gh reports as a 403, with the status
  first, the words on another line or in capitals, reads as a spent
  budget, not as a missing permission. A limit GitHub reports with no time it resets (a GraphQL
  `RATE_LIMITED`, gh's 429 or its words of a primary or secondary limit, a
  bare 429 to the anonymous reader, or a 403 to it with its budget spent or
  a `retry-after` whose time cannot be read) holds that budget out for 60
  seconds: the factory asks again after a minute. 1.x held it until now
  and asked again at once. A reset time or `retry-after` GitHub gives is kept, but
  never past an hour from the answer; one at or before the answer (a
  skewed clock, a negative `retry-after`) holds the minute. tehas's own
  curl calls (`tehas setup`, `tehasbot adapter-token`, `console pins`) read a
  403 with the budget spent or a `retry-after` as a limit too, by the same
  headers. They hold no budget: they stop and say it once.
  Readers: adopters (the GitHub budget), the consumer that runs many
  factories, the end-to-end suite.
  Adopter action: none.
- **The host files a drafted plan.** #3158.
  **File as a new issue** in a refine session files the drafted plan
  again: it ran `plan --confirm` inside the planner's container, whose token
  reads issues alone, and GitHub refused it. The host now files the plan as
  the factory's account, exactly as the question showed it. A plan too long
  for its comment is not filed, and a try that may have filed it is looked
  for before the next try files, so a plan is never filed twice.
  Readers: people on an issue, the end-to-end suite.
  Adopter action: none.
- **The surface list is `api/surface-2.0.txt`.** #3236, #3407.
  `api/surface-1.0.txt` is renamed `api/surface-2.0.txt`, the public
  surface of 2.x from 2.0, without the names 2.0 took out. From
  v2.0.0-beta.1, a public name of 2.x is only added: none is renamed or
  removed.
  Readers: the consumer that runs many factories and plugins, where they
  read the list.
  Adopter action: a program that read `api/surface-1.0.txt` reads
  `api/surface-2.0.txt`.
- **The factory floor leaves core.**
  #3291.
  Gone: the 16-bit game view that was the front page, with its stations,
  work order, issue board, sample tickets and JSON export, and its
  breakroom game Buzzword Buster: `fun/index.html`, `game-view.js`,
  `game-view.css`, `game-data.js`, `brick-wall.js`, `fold-fit.js`,
  `sample-issues.js`, `theme.js`, `stages.js` and the four scene pictures,
  the themes' `--game-*` tokens, and the `buzzwords` field of
  `live/status.json` with `state/buzzwords.at` and the hourly read of every
  issue behind it. The front page `/` is the plain dashboard, as
  `/dashboard` is, in both designs; `/floor` sends a reader there with a
  permanent redirect. The dock, the host messages banner, the versions
  line and the epics list are on the dashboard now. The dashboard's
  canonical address is `/`, and it carries no structured data: the
  floor's SoftwareApplication block is gone. This row supersedes the
  business page's line above that `/` is the factory floor, the row "The
  first stage is Idea" (#2877) and the Idea line of #2899: no page shows a
  ticket's stage now. The dashboard lists In line, Waiting for your review,
  Stopped, needs attention, and Completed.
  The game lives on outside tehas as tehas-app/buzzword-buster.
  Readers: adopters, visitors with a link to `/floor`, a reader of
  `buzzwords` in `live/status.json`, the consumer that runs many factories
  where it links a factory's floor, plugins that read the `--game-*`
  tokens.
  Adopter action: during the update, `/` answers 404 until the docs
  container is recreated, which `tehas update` does in its
  `docs --force-recreate` step and a person does by hand with the `docs`
  line of [Rolling back tehas](/host#rolling-back-tehas). Point a link to `/floor`
  at `/`. A program
  that read `buzzwords` from `live/status.json` stops: the field is gone.
  `~/tehas/state/buzzwords.at` is read by nothing and may be deleted.
- **analytics.db is at schema 8.**
  #3296.
  `runs.cost` and `run_roles.cost` go, and the views `v_lead`, `v_daily`
  and `v_versions`: the factory collects, a program that reads the copy
  works out its own figures. The raw tables stay as they are, the gate
  columns of `runs` among them. A file of schema 4, 5, 6 or 7 is migrated
  in place and keeps every row. `tehas analytics copy --json` reports
  schema 8. This takes the place of the pin of schema 7 above. The MCP
  tool `factory_session` and the lines of `analytics sessions` no longer
  carry `cost` or `roles[].cost`.
  Readers: the consumer that reads the analytics copies, adopters, MCP
  clients.
  Adopter action: a program that reads the copies pins `user_version` 8
  and `console/analytics/src/schema.pinned` of this release, reads no
  `cost` column and works out what the views gave from the tables. An MCP
  client reads no `cost` or `roles[].cost` from `factory_session`.
- **The analytics report leaves core.**
  #3296.
  Gone: `tehas analytics report` and the analytics program's
  `report [--json]`, the file `live/analytics.json` that `tehasbot status`
  wrote from it at each poll, the plain dashboard's "Last 10 days" section
  (`tehas-factory-days` and `analytics-data.js`), and the MCP tool
  `factory_stats`, which copied that file. A dashboard key is served three
  tools. `state/sizes.jsonl`, which only the report read, goes with the
  measure `tehas work` wrote it from and `console size`; the dispatcher's
  hold on a wide issue measures as before, under the same three
  `TEHAS_SIZE_MAX_*` settings. The factory collects its runs; a program that
  fetches the copy does the analysis. `tehas analytics copy` and the tables
  stay as they are.
  Readers: adopters, MCP clients, the consumer that runs many factories,
  the end-to-end suite.
  Adopter action: a person who read `tehas analytics report` fetches the
  copy with `tehas analytics copy` and reads it elsewhere. An MCP client
  stops calling `factory_stats`. `~/tehas/live/analytics.json` and
  `~/tehas/state/sizes.jsonl` are read by nothing and may be deleted.
- **A merged change may have no merge commit.** #3092.
  GitHub can answer a merged pull request with no merge commit, for an old
  or rewritten history. Such a change is read as merged with no commit
  given: it is no longer a malformed answer, and one such pull request no
  longer stops every read of merged changes. A commit that is there and
  does not read is malformed, as before.
  Readers: the end-to-end suite, the consumer that runs many factories.
  Adopter action: none.
- **Shipped is what a merged pull request of this repository closed.**
  #2992, #3247. `tehasbot status` reads the shipped issues and gives them
  `tehas:shipped` through the tickets port, by their close time. An issue
  closed only by a merged pull request of another repository is no longer
  shipped, and one closed by another repository's unmerged pull request
  while a merged one of this repository closes it now is. The list fills
  over a few polls after the update, a first read going back a day; a
  read that failed or was cut says so, stays stale, and asks the same
  window again rather than dropping issues silently; a reopened issue
  stays listed until newer ones push it out.
  Readers: adopters, people on an issue.
  Adopter action: none. After the update the marks fill themselves over a
  few polls.
- **The tidy reads what closed its issues through the tickets port.**
  `console tidy run` gives `tehas:shipped` by the rule `tehasbot status`
  uses, from the same closer and merged pull requests of this repository.
  A pull request of another repository no longer earns the label. A read
  that fails, or does not read one of the issues, is still one line,
  `WARN: tidy: the read of what closed these issues failed: <reason>,
  tehas:shipped was not added for N issues`; the reason is the port's
  outcome in tehas's words, not gh's.
  Readers: adopters who read the dispatch log.
  Adopter action: none.
- **Two settings name the adapters.** #3359.
  `TEHAS_CODE_HOST` names the code host and `TEHAS_TICKETS` the ticket
  tracker. In 2.0 each takes `github` alone, where `TEHAS_TICKETS=github` is
  the code host's own issues. A missing or empty setting means `github`, so
  an instance without the two lines loads unchanged. Any other value, `jira`
  among them, stops every command with 78 before any call: it is not built
  in this release.
  Readers: adopters, the consumer that runs many factories where it keeps
  an instance's settings.
  Adopter action: none. An instance may write `TEHAS_CODE_HOST=github` and
  `TEHAS_TICKETS=github`.
- **The last GitHub word for a pull request is out of the snapshot and
  the dashboard.**
  #3385, T9's supplier words. The sessions snapshot names the number of the
  pull request a run left `change`, the word the history lines of #2932
  already use for it: a line of `analytics sessions`, of
  `~/tehas/mcp/sessions.jsonl`, and the answer of `factory_session` carry
  `change` where they carried `pr`, and `prUrl` still names the link to
  the change. The dashboard's internal read-only list keys the pull
  request a start would have opened the same way:
  `readOnly.starts[].pr` in `live/status.json` is
  `readOnly.starts[].change`. The `pr` column of analytics.db's `runs`
  table keeps its name, the state store's history lines keep `pr` as the
  change's address, and the GitHub adapter keeps the word in its own
  language, where it names GitHub's own fields. The `pr` field of
  `api/refresh.schema.json`, which `tehas refresh --pr` answers with,
  keeps GitHub's word on purpose through 2.x: it is not renamed. No
  old word is kept as an alias.
  Readers: MCP clients, the end-to-end suite, plugins.
  Adopter action: a program that read a session line's `pr` number reads
  `change`, the same number under its new name; `prUrl`, the history
  line's `pr` address and the analytics copy's `pr` column are as before.
- **The store migrates from schema 23 only.** #3401. The store's migration
  starts at schema 23, which v1.3.0 and later wrote (`OLDEST` in
  `console/store/src/db.rs`): the steps for older schemas are gone, and a
  store older than that is refused with exit 78 before any file is copied,
  with a line that says to install a v1.4 release first. A store at 23 or
  newer migrates as before: one step at a time, each a transaction, keeping
  every row.
  Readers: `tehas update`, the end-to-end suite, adopters.
  Adopter action: a host on v1.3.0 or later (store schema 23) updates
  directly; an older one installs any v1.4 release first, then this one.
- **The settings of the 2.1 adapter are reserved.** #3386.
  The feature `adapter` registers as building: `TEHAS_ADAPTER`,
  `TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
  `TEHAS_ADAPTER_UPSTREAM_CERT`, `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`,
  `TEHAS_PLUGIN_ORIGINS_<NAME>` (one line per plugin) and
  `TEHAS_ADAPTER_EGRESS_DENY` gain rows in `api/settings-rules.json`,
  marked `building`. A line that sets one of them stops every command
  with exit 78 and names `adapter` before any call to GitHub, Docker or
  git, as does `TEHAS_ADAPTER=on`; `tehas api --json` gains
  `"adapter": false` in `flags`. Nothing else is visible: no command,
  label, `--json` field of another command, MCP tool, unit or program
  ([adapter](#adapter)).
  Readers: adopters, the consumer that runs many factories where it
  writes an instance's settings.
  Adopter action: none; a 1.4.x instance sets no such line. The lines
  become usable in the release that ships the adapter.
  In 2.1 the upstream lines became usable under
  [adapter-upstream](#adapter-upstream), and the deny and origins lines
  stay refused under [adapter-egress](#adapter-egress).
- **An unknown `TEHAS_` name warns once and loads.** #3386.
  A name of `instance.env` that starts `TEHAS_` and names no setting
  this release reads, and that it never read under an older name either,
  brings one line to standard error on every load: `<NAME> is no setting
  tehas reads: nothing uses it; remove it from the instance`. The name is
  kept, not dropped, and the load does not fail: a 1.4.x instance still
  loads. Names tehas knows stay silent, including the renamed and
  removed ones that already have their own lines
  ([troubleshooting](/troubleshooting)).
  Readers: adopters, the consumer that runs many factories where it
  writes an instance's settings.
  Adopter action: none. Take the warned lines out when it suits you.
- **Access is keyed by account id.** #3244, #3387.
  Part A keyed the allowed labellers and `state/account-ids` by the
  account's stable id; this carries the id into the plugin gate: a
  session, its codes and a sign-out name the id, not the login, so a
  rename cannot strand a session or move one across people, and an
  account whose id the gate cannot read matches nothing. The "No access"
  page names the login in lower case, as the site does.
  Readers: plugin keepers, a person told they have no access, anyone who
  matches an account between one read and the next.
  Adopter action: none. Settings that list logins still hold logins; the
  gate reads each one's id at sign-in.
- **A use of an approval needs its proof.** #3767.
  A refresh, the retry of a cycle a provider outage parked, a refine, the
  millwright's finish, the poll's automatic finish and a cycle's start
  from the unit accept only an approval whose row holds the proof of its
  label event or the host's own, by an account that stands on the list of
  accounts that may label at that moment. A retry or a refine rests on
  the approval its own cycle started from. A label applied at or before a
  recorded start starts nothing again. A start by hand with `tehas start`
  is exempt.
  Readers: adopters, people on an issue, the consumer that runs many
  factories, the end-to-end suite.
  Adopter action: approve again each issue to be worked, as the entry
  for schema 35 says.
- **A plan with no open points starts only on a credited planning label.**
  #3767.
  A plan a turn drafted with no open points starts only on a credited
  application of the planning label that its record of the start names.
  The plan is also refused when the issue's labels could not be read
  whole, so the label that vetoes the write cannot hide from a cut read.
  Readers: people on an issue, adopters, the end-to-end suite.
  Adopter action: none.
- **A start on an issue with `needs-human-attention` refuses.** #3767.
  A cycle takes `needs-human-attention` off only when its start answered
  it: the poll saw the label on a whole label list, or the start is an
  answer, a reply, an outage retry or one made by hand. Any other start
  that finds the label refuses, the log says why, and the label waits for
  an answer and a new approval.
  Readers: people on an issue, adopters, the end-to-end suite.
  Adopter action: answer the issue, then approve it again.
- **The poll holds what it cannot read.** #3767.
  An issue the poll could not read, or that is missing from every list it
  read, is never taken as closed: its cycle is not stopped, what it left
  is kept, and its planning session stays open. The poll says once why it
  holds such an issue. When the poll's decision ends in an error, only
  stops, removals of what a cycle left, closes of planning sessions and
  removals of containers no cycle holds apply. Nothing starts, no label
  changes and no comment is posted.
  Readers: adopters, people on an issue, the end-to-end suite.
  Adopter action: none.
- **What a deleted or moved issue left stays until `tehas stop`.** #3767.
  What a deleted issue, or one moved to another repository, left on the
  host stays until a person removes it with `tehas stop <issue>`. The poll
  never reads such an issue again, so it holds what it left without a log
  line.
  Readers: adopters.
  Adopter action: run `tehas stop <issue>` to clear what such an issue
  left.
- **The poll writes no label pins.** #3767.
  A label with no pin in `state/labels` grants nothing, and with no pins
  at all the log says to run `tehas labels`.
  Readers: adopters, the end-to-end suite.
  Adopter action: if the log says there are no label pins, or that a
  label has no pin, run `tehas labels`.
- **An idle poll makes 7 GitHub calls by default.** #3449, #3821.
  Corrected in 2.3: this row said 5, and left out the search that
  `console tidy run` makes at the end of each poll. No call was added; it was
  so in v2.2.3 already.
  The poll reads the issue queue through the ports, as smaller reads in
  place of one large page. An idle poll makes 7 GitHub calls by default, the
  one of its tidy among them, where 1.x made 1. `TEHAS_ISSUE_TYPES` adds one
  and `TEHAS_BRANCH_CHECK` adds one. Open issues that ask for nothing add
  none. These are the calls that `tehas status` shows. GitHub may count more
  requests: its plugin asks for the open issues that carry a label of tehas 25
  at a time, so more than 25 of them cost one request more for each further 25. The credit judge asks the
  repository's labels again only when it read an issue's history, so an idle
  poll asks them once.
  `TEHAS_POLL_BUDGET` counts time and writes, not
  reads.
  Readers: adopters (the GitHub budget), the consumer that runs many
  factories.
  Adopter action: a host that shares its GitHub rate limit with other
  tools plans for 7 calls for each idle poll by default, 8 with
  `TEHAS_ISSUE_TYPES` or `TEHAS_BRANCH_CHECK`, and 9 with both, and for one
  request more for each further 25 open issues with a label of tehas past the
  first 25.
  `TEHAS_POLL_BUDGET` needs no change.
- **A failed write that names a rate limit is read before it is sent
  again.** #3583.
  A GitHub write that failed with a 5xx, a time-out or a reset, and whose
  error also names a rate limit, is kept as `unknown` and read before it
  is sent again. It no longer reads as a spent budget, which could send a
  comment or a label a second time.
  Readers: people on an issue, adopters, the end-to-end suite.
  Adopter action: none.
- **A command stops with 78 when `shim/gh` cannot be run.** #3694.
  A command that asks GitHub stops with exit 78 and names the shim when
  `TEHAS_HOME` is set but the home's `shim/gh` cannot be run. It no
  longer falls back to the `gh` on `PATH`, which reached GitHub past the
  bot's token and the write log.
  Readers: adopters, the end-to-end suite.
  Adopter action: if `~/tehas/shim/gh` cannot be run, rerun `install.sh`.
- **`tehas update` holds when its hold file cannot be read.** #3610.
  A `state/update-hold` that is there is a hold whatever its text, also
  when it cannot be read, such as a dangling link. Only its absence lets a
  plain update run.
  Readers: adopters, the consumer that runs many factories.
  Adopter action: none.
- **The front page names the managing program.** #3656.
  The health file's `checks.manager` can carry `name`, read from the host
  setting `TEHAS_MANAGER_NAME` in `~/.config/tehas/env`, which the
  managing program writes beside `TEHAS_MANAGER_VERSION`. The versions
  line then shows that name beside its version. A manager that has not
  written the key still shows as `manager`.
  Readers: the consumer that runs many factories, adopters.
  Adopter action: none. A managing program may set `TEHAS_MANAGER_NAME`.
- **A comment a retry recorded before 0.25.0 reaches the cycle again.**
  #3570.
  A pull request comment that a comments retry recorded before 0.25.0 is
  handed to the cycle again, as an issue comment with its link. The runner
  had dropped it.
  Readers: people on an issue.
  Adopter action: none.

- **`tehas state pack` and `unpack` end with the signal's status.** #3380.
  A TERM, HUP or INT that comes after a pack or unpack has finished with
  its working directory now ends the command with 128 and the signal's
  number (HUP gives 129), as the default does. 1.4.x dropped such a
  signal and went on. A signal that comes while the directory is made
  removes it, so none is left behind.
  Readers: the consumer that runs many factories, where it moves one.
  Adopter action: none. A program that sends a signal to a pack or unpack
  reads its status as that of a stopped command.
- **An answer that cannot be read holds what rests on it.**
  From v2.2.3, where the site answers and the answer cannot be read, the
  poll holds the one issue it was asked for and decides the rest. The log
  says `skip #N: it could not be read this poll (...)`, and the poll ends
  with exit 1 once the rest is decided, or it says `skip #N: its text was
  changed by 'unknown' ...`, for an edit history. Before, the poll decided
  nothing after such an answer for the edit histories of several issues, for
  the pull request of a refresh, and for the comments of more than five
  issues. When the open pull requests cannot be read no cycle starts in that
  poll, `hold.why` is `unreadable`, and the rest goes on with exit 0;
  before, the poll decided nothing. A call that fails is as before, but one
  for the open pull requests that times out counts as one that cannot be
  read. An idle poll makes one GitHub call more for each ten open pull
  requests of the factory's own, beside the 6 to 8 named above. Pull requests
  that close more than 50 issues each cost some calls more, at most five for
  each read that gives them.
  Readers: adopters (the GitHub budget), the consumer that runs many
  factories, the end-to-end suite.
  Adopter action: a host that shares its GitHub rate limit with other tools
  plans for those calls. A script that waits for `ERROR: unreadable ...` in
  these cases reads the `skip` line or the hold.

## Features still being built

A feature is `building` or `shipped` in a release (`console/core/src/features.rs`).
Only a shipped feature can be on. A building feature leaves nothing on the
frozen surface ([the rules for 2.x](#the-rules-for-2x)), save the fields of
an adapter's route table ([plugins](#plugins)): its switch set to
`on`, its selector given any value, or a line that gives one of its own
settings a value, stops every command with exit 78 and names the feature; it adds no command, no label, no
`--json` field and no MCP tool; and its settings, its key in `flags`, its
commands, fields and MCP tools are not contract until the release that ships
it. `tehas api --json` lists every feature in `flags`, `false` while it is
building, and a shipped feature's word in `features`.
`api/settings-rules.json` marks the rows of a building feature
`"building": true`. `api/commands.txt` marks a command of a building feature
`building=<feature>` at the end of its row, and a flag of one that a public
command gains `--flag:building=<feature>`: neither is on the surface until
the feature ships. The open surface list can
hold the planned names of such a feature too, each on a comment line that begins with
`# building=<feature>`: it says what is coming and is not on the surface. The last rows of
`api/commands.txt` are no commands of tehas: they are `TEHAS_GH`,
the variable that says which program `gh` is in the container of a cycle or a
planning turn, and the `gh` commands that `tehas-forge` answers under that name.
They are public from 2.3, and `tehas api --json` does not list them.
Promoting a feature to shipped only adds. A lab host
proves a building feature on a build that reads `TEHAS_TEST_FEATURES`, which
no release does: see [proving a building feature on a lab
host](/tools-update#proving-a-building-feature-on-a-lab-host).

**Shapes fixed for 2.1 (amendment, owner, 2026-12-07).** Three building
features carry shapes that later 2.x releases build on: the runner commands
(#4210, feature `remote-runner`), the event envelope and its read (#3167,
feature `outbox`, setting `TEHAS_OUTBOX`) and the work order field (#4290,
feature `work-orders`). Their schemas, field names, command names and exit
codes are fixed at the 2.1.0 release even while the feature stays building:
from 2.1.0 on they only gain, as a shipped surface does, and the release
that ships a feature adds its behaviour without changing its shape. Until
2.1.0 they may still change. The rest of this section holds for them: while
building, the switch stays refused and nothing of them is on the frozen
surface. Two parts of #3167 join the frozen Events row ([What is frozen
and how](#what-is-frozen-and-how)) and the Events rule of [the rules for
2.x](#the-rules-for-2x) when #3167 lands: the shape
`<subject>.<what-happened>` of an event name not in `api/events.txt`, and a
reader that skips such an event or passes it on whole. Of #3167 only the
envelope's `seq` and the page of the events read are building. The harness
version shape (#4241) is not a building feature: it ships in 2.1 on the
frozen surface. The health file says `checks.harness`, `tehas status`
always serves `versions.harness` and the MCP `factory_status` answers
`harness` on a host with a harness; the names of the last two are on the
2.0 surface list (`api/surface-2.0.txt`).

What each registered feature leaves visible while its flag is off:

### lean

Shipped in 2.4, and on: the lean driver has been the only driver since 2.4
(T13). The switch has no off state: a line of `TEHAS_LEAN=off` stops every
command with exit 78 and says to take the line out.

- `tehas api --json` has `"lean": true` in `flags`, and the word `lean` in
  `features`.
- `TEHAS_DRIVER` loads with an empty value or with `lean`; a line of
  `classic` stops every command with exit 78 and says the lean driver is
  the only driver since 2.4: take the line out. The word
  stays in the rules file as an inert name through 2.x.
- A start with no driver label runs lean. A start asked for by a label on
  an issue whose text holds no `pi-spec v1` block starts nothing and asks
  for the block; a retry tick and a refresh follow the record of the start
  they follow. Where that record names no driver they need the block too.
- `tehas work --driver lean` runs lean; `--driver classic` is refused with
  the same words, and the flag keeps its name through 2.x.
- The labels `tehas:lean` and `tehas:classic` stay in the label set, so
  `tehas labels` does not remove them. `tehas:lean` from an allowed account
  starts the issue on lean. `tehas:classic` starts nothing: a poll asked to
  start on it says the lean driver is the only driver since 2.4 and asks a
  person of `TEHAS_ALLOWED_LABELERS` to take the label off. An issue with
  both labels starts nothing.
- An approval record that names driver `lean` runs lean. A record that names
  no driver is of a start approved before 2.4. A retry or a refresh on it runs
  lean, by the rule of a new start: without a `pi-spec v1` block in the issue's
  text it starts nothing, and tehas says so on the issue. A record that
  names driver `classic` runs nothing: `tehas work` stops with exit 78 and
  says the lean driver is the only driver since 2.4 and to raise the
  approval again, and the poll says the same on the issue. The store keeps
  the word in old records, and history and analytics keep reading it.
- No command, no `--json` field, no MCP tool.

[Choosing the driver](/operating#choosing-the-driver) says how the driver is
chosen.

### plugins

Building since v1.2.0, and off in 2.0. 2.1 builds the plugin
specification that is current at 2.1, the one the release writes in
`docs/specs/2026-11-25-plugins-2.0.0-operator.md`: a plugin ships its code
as JavaScript, with its optional WebAssembly modules beside it, all under
`dist/`, which is vetted before anything of the plugin is enabled, and its
drivers run as components for the world `tehas:plugin` inside the operator
of `console/operator`, on wasmtime. Plugins stay outside 2.0's frozen
surface, save the fields of an adapter's route table and its persisted
operations (below), and the
mechanisms of the 1.x plugin specifications are not promised: a plugin's
build and container, its settings, the gate, the
manifest and its grants may change or go in 2.1. What 2.x promises plugins
is in [the rules for 2.x](#the-rules-for-2x) and in what 2.0 holds for
2.1, below.

Shipped in 2.1, and lifted: the release that held plugins off now turns
them on with their switch. `api/surface-2.1.txt` freezes the
word `plugins` of `features`, the field `flags.plugins`, and the seven
settings `TEHAS_PLUGIN`, `TEHAS_PLUGINS`, `TEHAS_PLUGINS_MAX`,
`TEHAS_PLUGINS_OFF`, `TEHAS_PLUGIN_GRANTS_<NAME>`, `TEHAS_PLUGIN_ACCESS` and
`TEHAS_PLUGIN_GATE_ADDR`. The five commands of `tehas plugin` and the two
flags of `tehas setup` below are frozen in `api/surface-2.1.txt` too: names
only, and a later release adds to them and renames none.
`api/plugin-check.schema.json` ships in 2.1: the shape is frozen at 2.1.0
and is only added to after it, and its 8 fields are on the surface list now.
The other plugin schemas are
frozen in `api/surface-2.1.txt` too, names and fields as the release ships
them, and a later release adds to them and renames none. Off by default;
`TEHAS_PLUGIN=on` or `1`
turns the feature on: the verbs that need the feature run,
`tehas update` fetches and prepares each pinned plugin and restarts the
gate, and install.sh installs the gate and its unit. A person's access to
a plugin's view reads the code host's
`Identity::standing`, and a custom role counts as `read` at most, never
above.

- `tehas api --json` has `"plugins"` in `flags`, `true` with the switch on
  and `false` off, and the word `plugins` in `features` either way.
- The six own settings `TEHAS_PLUGINS`, `TEHAS_PLUGIN_GRANTS_<NAME>`,
  `TEHAS_PLUGINS_MAX`, `TEHAS_PLUGINS_OFF`, `TEHAS_PLUGIN_ACCESS` and
  `TEHAS_PLUGIN_GATE_ADDR` are checked by their rules and against each
  other: a malformed line stops every command with exit 78.
- With the feature off, the list form, `tehas plugin` and `tehas plugin
  --json`, answers with exit 0: it shows the adapter's row and each plugin as `off` with the
  reason, and runs no plugin. `tehas plugin review`, `tehas plugin skills`,
  `tehas plugin views`,
  `tehas plugin test` and from 2.3 `tehas plugin take`, `tehas plugin disable`,
  `tehas plugin remove` and `tehas plugin update` exit 78, and `tehas update` still fetches and
  builds no plugin. `tehas plugin check <dir>` runs: it reads a local
  folder and no settings, and its `--json` answer is
  `api/plugin-check.schema.json`. `tehas help plugin` prints
  its text, and the list of `tehas help` does not name it.
- `api/plugin.schema.json`, `api/plugin-review.schema.json`,
  `api/plugin-manifest.schema.json`, `api/plugin-ctx.schema.json` and
  `api/plugin-test.schema.json` and
  their samples stay open and are not contract until they leave the open
  list.
- `tehas plugin views --json` prints `api/plugin-views.schema.json`. It is
  only added to: a reader passes over a field it does not know, and does not
  show a view with a `method` or an `open` it does not know. `reads` is null
  where the manifest does not say what a view reads, which is not an empty
  list.
- A row of `tehas plugin --json` has `external`, always `true`, only when
  the vetted list the host accepted has a standing entry of the plugin at
  the row's commit that flags a package built outside tehas. A row without
  the field is of a plugin that is not external. A reader takes `false`
  as it takes a row without the field.
- `api/adapter-routes.schema.json`, an adapter's route table, ships in 2.1:
  the shape is frozen at 2.1.0 and is only added to after it, and its 26
  fields are on the surface list now. Its enums are closed and fail
  closed, with no room for a value they do not name: a table with a new
  value needs a newer factory, which an older one refuses. A route's
  `operation` is a letter, then letters, digits, `_` and `.`, so a graphql
  route names its document by the document's own name. A graphql route's
  `type` is `query` or `mutation`, a query when left out, and no other
  kind of route has one. `methods` maps each port method the adapter
  supports, such as `code-host-writes.mark_change`, to its credential
  kind, its `writes` and the route operations it may send, each the
  `operation` of a route of the table, and for a write method its
  `intent`: each field of the typed intent core sends with a call of it,
  by its name, with its `ty`. The list is closed, so an intent field it
  does not name is refused, and a method of no writes has no `intent`. A
  table of no `methods` holds as it did. A variable's `ty` is one of `number`,
  `bigid`, `sha`, `ref`, `tag`, `filename` (1 to 255 bytes of visible
  ASCII, no `/`, `?`, `#`, `%` or `\`, never the lone `.` or `..`, so a
  name the site itself writes percent encoded is refused), `label` (1
  to 50 bytes of letters, digits, `:`, `-`, `_`, `.`, `/` and the space;
  in a path it fills one segment, the slash written `%2F` and the space
  `%20`, and a part that is empty, `.` or `..` is refused), `login`, `datetime`, `cursor` (1 to 256 of `[A-Za-z0-9+/=_-]`),
  `text(max)`,
  `bool`, `word` (the word of a reach: a
  letter or underscore, then letters, digits, `_` and `-`, to sixty-four
  of them, the shape the host holds the instance's owner and name to
  when it fills a row of that type), `code` (letters, digits, dash and
  underscore, 1 to 256, the `code` def of `api/plugin-manifest.schema.json`),
  `link` (an https address of visible characters, body only, its def
  beside it) and `client` (1 to 255 visible ASCII, body only, its def
  beside it), and `list(ty)` of any of them, each with a `?` after it
  for a value that may be null. The four credential words `word`,
  `client`, `code` and `link` are filled by the host alone: each stands
  on a variable whose `source` is `instance`, `taken` or `holder`, the
  rows the credential ports answer, never on `adapter`, `argument` or
  `intent`, never inside `list()`, never with a `?` after it, and never
  as the `ty` of an intent field. From 2.5 a table with one of them as the
  type of a query key is refused when it is read, by `tehas plugin check`
  too. A variable's
  `source` is `instance`, `argument`, `intent`, `adapter`, `carried`,
  `taken` or `holder`: `instance`, `argument` and `intent` are filled by
  the host, `intent` being a field of the call's typed intent, `adapter`
  is given by the component and held to its type, `carried` is the figure
  a write takes from the answer of a read this very call made, and
  `taken` and `holder` are the credential ports' own: the ports answer
  those rows, the host loads them and never plans one, and the component
  never sends one. A persisted route's variable is never `adapter` on a
  mutation, and a write under a root takes the component's word in its
  path only where the vetted entry's reach names the route as chosen.
  A chosen route that ends in a variable and carries no figure ends in a
  label's name, a segment that may carry a slash (`%2F`): vetting takes
  it only where a fixed word stands just before that variable, past the
  root, and every route of the table at that place types it `label`.
- `api/adapter-operations.schema.json`, an adapter's persisted GraphQL
  operations at `dist/operations.json`, ships in 2.1 on the same terms:
  frozen at 2.1.0 and only added to after it, its 6 fields on the surface
  list now, its enums closed and failing closed. Each operation holds its
  name, its type, `query` or `mutation`, the sha256 of its text and the
  text, one document of exactly that one operation. The adapter names an
  operation by a request body of exactly `operation`, its name, and
  `variables`, never a document, and the host sends the text it holds.
- `api/vetted-list.schema.json` is the shape of the signed vetted list of
  our own plugins, and `api/plugins-signers.schema.json` that of the
  signing identities a host accepts for it. A vetted entry names its
  `version` beside its `commit`, and the signers file and
  `api/plugins-blessed` name a repository by its numeric repository id.
  The release's own `api/plugins-signers`, the file a host reads, arrives
  in a later prerelease. Both schemas ship in 2.1 on the same terms:
  frozen at 2.1.0 and only added to after it, their objects closed, and
  their fields in `api/surface-2.1.txt` from v2.1.0-beta.3.
- 2.3 takes wider values in six places. None of them refuses what 2.2
  wrote; who reads the file decides what an older reader does with the new.
  - `api/plugin-manifest.schema.json`: a route of `adapter.reach.exact` may
    name eight `grants`, one more. The host reads it, from a plugin: a 2.2
    host refuses that plugin and no other.
  - `api/vetted-list.schema.json`: the same in a vetted entry's `reach`. A
    host reads it, from the signed list: a host of 2.1 or 2.2 refuses the
    whole list for one such entry, as for one with a field it does not know,
    even if that field is null. It then goes on with the list it had, or
    with its release's own entries. A host of 2.2 does not know `external`
    and `settle_seconds`; a host of 2.1 does not know these two, nor
    `label`, `operations`, `reach`, `docs`, `git_root`, `container_hosts`,
    `kit_sha256`, `kit_names` and `token_shapes`, which 2.2 added. So a
    signed list that hosts before 2.3 read holds no entry with any of these.
  - `api/plugin-skills.schema.json`: the pattern and the length of a skill's
    `id`, words with digits up to 64 characters. Programs that read
    `tehas plugin skills --json` read it.
  - `api/plugin.schema.json`: the pattern and the length of a `skill:` word
    in `grants`, for the same ids. Programs that read `tehas plugin --json`
    read it, the industry among them.
- The signed list is two files from 2.3 on, in the same release of the signing
  repository, each with its `.sig`. This release accepts no fetched list, as it
  has no signature check; what stands here on accepting one holds from the
  release that has the check:
  - `plugins-v2.json` is what a host fetches from 2.3 on. It never takes
    `plugins.json` in its place.
  - `plugins.json` stays for hosts of 2.1 and 2.2, in the form that 2.1 reads.
  - The number is the form's, not tehas'. Whoever adds a field or a value that
    a released reader refuses gives the file the next number.
  - Both files have one serial and name the same plugins. What is taken off or
    blocked in one is taken off or blocked in the other in the same release. A
    plugin whose entry 2.1 cannot read stands in `plugins.json` at an earlier
    commit, or as `building` with no entry: there that word also says that
    this file cannot hold the entry.
  - A host keeps the two apart, `state/vetted/plugins-v2.json` beside the
    `state/vetted/plugins.json` that 2.2 stored, and never writes the older
    one. It accepts no list with a serial below the higher of the two. Until
    it has a `plugins-v2.json` the older list is in force. If the older one
    has the higher serial, because the host was back on 2.2, what either of
    them blocks or does not name is held until a new list is accepted.
- The state store has the table `plugin_runs` from schema 19, empty.
- `live/plugins.json`, the plugins menu, is written only while the feature
  is on and a ready plugin is granted `menu` or the bare v1 word `view`, so
  a release writes none. Its shape is not contract until a release turns the
  feature on.
- `tehas-plugin` and its units are not installed, and no plugin container
  starts.
- The gate's program `tehas-plugin-gate` and its unit
  `tehas-plugin-gate.service` are installed only while the feature is on, so
  a release installs neither. The edge router sends the names `plugin-*` and
  `plugins*` to the gate in every release; with no gate they answer 503.
- The flags `--app-client-id` and `--app-secret-file` of `tehas setup` belong to the
  feature and are frozen with it in `api/surface-2.1.txt`.
- `tehasbot adapter-token --read`, the gate's reads, belongs to the
  feature and is not contract until a release turns the feature on. It names one
  repository and only what its caller needs: `TEHAS_REPO` with Contents, Issues
  and Pull requests read, kept in `state/adapter-read`.
- No label, no `--json` field of another command, no MCP tool, no file under
  `live/`.

What 2.0 holds for 2.1's plugins:

- **What no plugin removes.** A plugin may add phases anywhere in the
  status flow, and may skip or hide an optional phase under a grant a
  person gives. Approval, `tehas:ready` applied by an account
  of `TEHAS_ALLOWED_LABELERS` (hard rule 5), is never removed by a plugin.
  The merge is a gate whose only policy in 2.x is a person. The grant word
  `merge` is reserved and refused with 78 as not in this release; a later
  release may open it behind an explicit owner setting. Its phase labels
  are `tehas:p-` ([the rules for 2.x](#the-rules-for-2x)).
- **Questions.** A plugin may answer a question, or skip it, under
  `answer:<kind>` from 2.1: one plugin per kind, and a person's answer
  wins. 2.0 refuses the word as reserved, like the other words of 2.1, and
  reserves `how` `plugin` and the field `plugin` in `api/answer.schema.json`
  ([the rules for 2.x](#the-rules-for-2x)).
- **The events a plugin can see.** The events named in
  `api/events.txt` and their gates, by the names and
  schemas in `api/` ([the rules for 2.x](#the-rules-for-2x)). A listener's
  answer to a gate is an answer by `api/gate-answer.schema.json`; where a
  listener writes it, and how a plugin is granted an event, are 2.1's
  plugin specification. The first gate, the `before` side of
  `cycle.started`, comes in 2.1.
- **The grants in 2.0's code**, not promised: a plugin asks in its
  manifest and a person grants for the plugin's commit. The one hook
  grant the code takes is `hook:after:change.offered`; every other `hook:`
  word is refused as not in this release, and 1.x's `hook:after:work` is
  refused, with no alias.
- **What plugins read of an approved body.** `start.approval.bodySha256`
  of `tehas start --json` and the reader of lean's `pi-spec v1` block,
  `spec_block` in `console/core/src/plan.rs`, stay through 2.x: the
  `goldfish` plugin reads the spec from the approved body through them.
  `bodySha256` is the sha256 of the body with its carriage returns dropped,
  as `body_sum` in `console/core/src/approval.rs` takes it, so a reader that
  hashes the body itself drops them too.
- **Where a feed is read.** From 2.1 a run granted `feed:<name>` reads
  it with `fs.read` at `/feed/<name>.json`, read-only, as the feed stood
  at the run's start; without the grant the path is refused. `/feed/` is
  the feeds' alone: no other input is served there, and a product file
  named `feed/x.json` is read at `/product/feed/x.json`, never as a feed.
  A granted feed that is missing fails the run with exit 78, never read
  as empty, and the run records which snapshot it read. Held by
  `console/plugin-api/tests/grant_laws.rs` (`a_feed_is_read_only_at_its_own_path`,
  `each_root_is_tied_to_its_grant`, `read_only_roots_refuse_writes` and
  `a_path_outside_the_roots_is_refused`); the operator that places the
  files and records the snapshot is still being built.
- **A tool's typed blocks.** A tool's answer may carry typed blocks from
  2.1; their schema will live in `api/`, so the block vocabulary has one
  owner, as the events have.

What core keeps for the plugins that take over the features 2.0 removed.
Both are live in core: the edge routes `item-<n>.<domain>` to
`~/tehas/items`, and `console/attach` fetches the images a cycle is given.

| Kept | Where | For |
| --- | --- | --- |
| The edge's static serving of an item at `item-<n>.<domain>`, from `~/tehas/items` | `host/edge/router.Caddyfile` | the lab plugin |
| Fetch, limits, sniff and manifest | `console/attach` | the lab and `given` plugins |

### adapter

Shipped in 2.1. Nothing of the adapter is in 2.0 save the fields of its
route table, which are on the surface list now and ship in 2.1
([plugins](#plugins)). `api/surface-2.1.txt` freezes the setting
`TEHAS_ADAPTER` and the field `flags.adapter`, which is `true` on every
release while the selector is unset, empty, or names that default.

The adapter has no switch. `TEHAS_ADAPTER` is its selector, one for every
role: unset, empty, or the one plugin name the release's default entries
carry selects the adapter the release names as its default, and `off` and
`0`, the words the 2.0 manual wrote for that default, load as unset
(tehas-app/tehas-factory#5110). Choosing
that default by its name does what the line taken out does. The name is
the entry's own word, never the label it shows a screen. This release takes
no other value: any other value,
`on` and `1` among them, and any `plugin:` form, stops every
command with exit 78 and names `TEHAS_ADAPTER` with the reason, a line
naming the one value it takes, before any call or write. Values are only added within 2.x: a value refused today may
be accepted by a later 2.x release, and a value once accepted never changes
its meaning. `plugin:<name>@<40 lower hex>` is the planned admin pin, the
full commit of a blessed plugin: it is not accepted yet, and its form is
fixed only when its reading and its wiring land, as an addition named then.
In `api/settings-rules.json` its row has the rule `selector`, no default,
and no `building` mark.

- `tehas api --json` has `"adapter": true` in `flags`, and the word
  `adapter` in `features`.
- The adapter's upstream is a feature of its own, shipped in 2.1:
  [adapter-upstream](#adapter-upstream). The hosts its egress refuses and
  each plugin's origin are another feature, still being built:
  [adapter-egress](#adapter-egress).
- The worlds `tehas:adapter` and `tehas:plugin`, and
  `api/adapter/shapes-3.1.0.txt` and `api/wit/shapes-2.0.0.txt`, keep the
  number of their specification, not the release's. The plugin's world is
  2.0.0 through 2.x; the adapter's world became 3.0.0 in the first
  interface pass of 2.2, with the socket's PROTOCOL_V 2, and is 3.1.0 in
  2.3. The minor 3.1.0 only adds to 3.0.0: the code host's `diff` and
  `merge-ways`, its writes' `set-draft` and `merge-as`, the tickets'
  `label-names` and `parts-since`, the board's `work-items`, `untold` of the
  blueprints and the code host, and the read-only `runs` resource. `api/adapter/shapes-3.0.0.txt` stays beside the new
  list, and a law holds that every member of 3.0.0 stands unchanged. The
  host still loads a component built for 3.0.0, and answers each method it
  lacks `refused` of `unsupported` with nothing sent to the site. The host
  serves the code host's four to a component of 3.1.0, on every socket
  that serves their port: `diff` streams as `download` does, and
  `merge-ways` is a read. `set-draft` is a write of a cycle, a session and
  an agent. `merge-as` needs the merge grant, as `merge` does, which the
  supervisor names for a cycle's `merge-as` and nothing else, and merges
  only a change that the factory's own account opened, another cycle's
  too, where the supervisor's rules above do not hold a cycle to its own; it names the base branch the caller
  checked, and a change that merges into another one is a `conflict` with
  nothing merged; asked to drop the head, the host reads the change first
  and deletes only its own branch, never a branch of another project or
  the default branch; the answer names a branch that was kept. The GitHub
  adapter of this release deletes none: its answer names the branch, which
  still stands. On a site
  that cannot hold a merge to a base, the base can change in the moment
  between the adapter's read of the change and its merge, and the merge
  then goes through. A merge whose answer was lost, its change then found
  merged into another base, is `unavailable` of `maybe`, not a `conflict`.
  A person's own token is served both
  reads and both writes. For the forge.sock of a session on a person's token
  it is served twenty-five methods more: an issue read, its comments and the
  search of issues; a ticket, the recent ones, their labels and the names of
  the project's labels; what the reads of issues and of pull requests leave
  untold (`untold`, two methods, which send nothing); an issue
  opened, edited and commented on; a label set, taken off and made; a change
  and the list of changes, its reviews, conversation and checks; a change
  opened, edited and commented on; and the newest workflow runs and one run
  by its number. The console's socket alone serves
  them to it. The host serves a component of 3.1.0 its `runs`
  too, a read: a page of the newest runs a filter takes, with `more`, and
  one run by its number. The dispatcher's, the cycle's, the console's, the
  MCP server's and the agent's sockets serve them; the plugin gate's does
  not. Every scope that reads opens them, and so does a person's lent token;
  `files` does not.
- The GitHub adapter of 2.3 reads the open pull requests that would close an
  issue past GitHub's first page of them. A
  read where that page is whole costs no call more. Any other costs up to ten
  calls for the open pull requests of the repository, and up to ten more for
  single pull requests, their links and the pages of single issues. A host that
  shares its GitHub rate limit with other tools plans for those calls. The
  adapter gives ten open pull requests of an issue at most, those whose branch
  is in the repository first.
- `adapter.settle_seconds` in an adapter's manifest says how long, from the
  end of a call whose answer was lost, a write of its site may still land or
  stay out of its reads: 1 to 600, and 600 where it is absent. The factory
  reads it from the release's list of vetted plugins. Only a whole read that
  began after it says that such a write was not made.
- A release installs its program `tehas-adapter` beside the console; an
  install from a checkout leaves it out. The health file's `checks.adapter`
  is `{on, installed}`, with `reason` when it is not installed. The
  dispatcher, the cycle supervisor, the MCP server and the plugins' gate
  take their ports from the adapter host only where it is installed and
  the host's own units give them its socket directory. GitHub Plugin
  serves a factory through the adapter host: the units give its callers the
  socket directory wherever the adapter host's unit stands (`bootstrap.sh
  plugins <user>` writes each caller's drop in with it). Once given,
  a socket directory that is empty, or an adapter host that cannot be
  reached there, stops them with exit 78 and says why. No command,
  no label, no `--json` field of another command, no MCP tool, no unit.
  The one exception is `tehas plugin --json`: the adapter's row and the
  top level `adapter`.
  What the adapter's parts promise beyond this is contract when a release
  names it.
- The adapter host serves at most 16 connections at once, over all its
  sockets. Of the 16 it keeps one place each for the dispatcher's, the
  console's and the MCP server's sockets, which no other socket can
  take. The other 13 are shared: every socket may take them, and the
  dispatcher's, the console's and MCP's take them only once their own
  place is held. So whatever every other socket asks, one connection
  each of the dispatcher, the console and MCP is served. A second
  connection of any of the three past its own place takes a shared
  place if one is free, and is otherwise refused at once: it is closed
  unread and nothing is sent. A command of the console asks once more
  after 2 seconds, a status run by its own rule below, and no other
  client retries.
- All running cycles share the one cycles' socket, which holds at most
  4 of the shared places (`MAX_CYCLE`), and the agent's holds at most
  3. Every connection a cycle makes to the host counts against the 4:
  its supervisor's, its attachment checker's and its status pass's.
  tehas-cycle sets the cycle's mark, `TEHAS_CYCLE_MARK`, in the
  environment of every program it starts, and a command that would ride
  the console's socket rides the cycles' under it, a socket that serves
  no port the console's does not. The mark passes on to what those
  programs start in turn; the closed start of an attachment checker
  drops it, and a cycle sets it again on the checker it starts. A forge
  supervisor, a cycle's, a planning turn's or a dev session's on the App's
  token, rides the cycles' socket alone, never the console's, and holds at
  most 2 of the 4 places. That of a session on a person's token rides the
  console's alone, with one connection and only while a call waits. On the
  cycles' socket any two busy supervisors fill them, and a further call of any of
  them, a cycle's status pass and checker included, is refused unsent
  until a place frees. So no more than 4 cycles'
  host connections, checkers and status passes included, run at once
  together, below the 7 cycles an instance runs at once by default
  (`TEHAS_MAX_CYCLES`); a cycle's call past them is refused unsent until
  a place frees.
- The plugins' gate's socket holds at most 2 of the shared places
  (`MAX_GATE`). The gate answers the web, up to 64 connections at once,
  and each of them that asks the host rides this socket; past the 2 a
  gate call is refused unsent, as past any bound, and the gate answers
  its web caller as it does when the host is away: 503 with its page
  saying the host could not be asked, or a bare 503 to a call of the
  view, and 403 to a press, whose access check failed. So however much
  the web asks, the gate leaves 11 shared places, and a cycle and the
  agent are each served beside it. The gate's one held connection and
  one sign-in fit in the 2; a second sign-in at the same moment gets
  the 503 page and is tried again by the person.
- The dispatcher's poll holds the dispatcher's place with its own
  connection, and lets go of it before each run of its own it starts:
  `tehasbot status`, `console tidy run` and health. It sets the
  dispatcher's mark, `TEHAS_DISPATCH_MARK`, on those runs alone, and a
  command that would ride the console's socket rides the dispatcher's
  under it, a socket that serves no port the console's does not and no
  person's call; the cycle's mark wins where both are set, so a status
  pass a cycle starts counts against the cycles' 4. The closed start of
  an attachment checker drops the dispatcher's mark. Each run holds one
  host connection at a time: the status run's writes, reads and pages
  share one, which it closes before it starts its children (the epics'
  read and the MCP server's tickets), each holding one of its own, and
  it opens one again after them only to mark the issues found shipped;
  the tidy's words, reads and writes share one. The poll's next call
  after a run connects again. So with the cycles at their 4 and every
  other shared place taken, the poll's status run and its tidy are
  served, and so is one connection of a person's console command beside
  them, and one of an MCP read. A status run, the poll's or a cycle's,
  whose first connection the host refuses by closing it unread with
  nothing sent asks once more after 5 seconds, the host's own quiet
  limit; refused again, it says so and ends as before, and the next run
  asks again. The run cannot tell such refusals apart, so it retries any
  of them: past a bound, or of a caller the host does not admit, such
  as a user missing the instance's group, whose peer check fails. Its
  words say both ("the host closed the connection unread: past a bound,
  or a caller it does not admit"), and the host's own log names which.
  Nothing of the run was sent before the retry, so nothing is sent
  twice. One connection of a run may stand beside
  its own: on the direct path, the renewal of the host's token, where a
  call of the run finds the kept token at its end, asks the host's
  credential port on the cycles' socket, counted with the cycles.
- A connection past any of these bounds is closed before a frame of it
  is read, and its caller reads that as a host that is not there, with
  nothing sent. A place comes back when its connection ends, however it
  ends.
- `Identity`'s `public` fact, the code host's public view asked of
  identity, is host only for all of 2.x: the world holds no
  `public` export, the adapter host answers it, and no 2.x minor joins it
  to the world.

### adapter-upstream

The path through an adapter upstream is still being built, does no work in
this release, and a factory that has to work names no upstream.

Shipped in 2.1. The upstream the adapter speaks to, its pinning and the
client certificate the adapter host presents to it, reserved under
`adapter` since 2.0. `api/surface-2.1.txt` freezes the word
`adapter-upstream`, the field `flags.adapter-upstream` and the settings
`TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
`TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, whose
rows in `api/settings-rules.json` carry no `building` mark. It also freezes
the flags `--upstream`, `--upstream-spki`, `--upstream-cert` and
`--upstream-cert-key` of `tehas setup`.
`TEHAS_ADAPTER_UPSTREAM` names the upstream; unset, empty or `direct`
names none.

`flags.adapter-upstream` is `true` while `TEHAS_ADAPTER_UPSTREAM` is unset,
empty, `direct` or a well formed upstream: naming an upstream never turns
the feature off. `flags.adapter-upstream` reports that this release has the
feature, and `TEHAS_ADAPTER_UPSTREAM` says which upstream the adapter host
speaks to.

The mint port exists and the factory's own calls use it: with an
upstream named, the token of a cycle, a planning turn or a session, the
token of the host's git, and the ones `console
ids record` and the `tehas setup` project pin read with are all minted
through the upstream. The other asks of `tehasbot adapter-token`,
`--check` and `--read`, stop there with 78:
the App is asked nothing on the upstream path. The words that go out,
`--access`, `--release` and `--login`, answer a one-line what-to-use and
exit 64 on either path. Where no adapter host
answers at the setup, the setup defers the project pin and the ids
record to the first `tehas update`: the update records the project pin
first, asked of GitHub only when none is on record, and the ids record
after it, both through the mint, and a mint or a pin read it cannot get
stops the update with 78 on a line of its own, the state unchanged. The
deferred setup also leaves a mark of its own, `state/project-pin-owed`;
the first poll start with an answering host records the id once, before
its first mint, and takes the mark away. A token the host mints for a project
other than the id on record is dropped with 78 and the
project-made-again words. Behind a gateway the mint is the gateway's,
and the gateway holds the factory to the gateway's own project: the
token of a cycle, a planning turn or a session is asked of the adapter
host's credential port, whose answer names the project and its id the
gateway gave, and the token command holds both, the project to
`TEHAS_REPO` and the id to the one on record, before it keeps the
token; a token for another is dropped, kept by no hand, with exit 1. A
state store that cannot answer the id on record drops the token as well,
with exit 1 and the store's own line, and holds no later ask off. With
no record on the pin a mint is refused only by the run that records. A
person's command reaches the mint port through the socket directory
named in `~/.config/tehas/adapter-sock.env`, the file `bootstrap.sh
plugins` writes for it. A `TEHAS_ADAPTER_SOCK_DIR` set but empty, or
holding bytes that are no text, stops the command with 78 as a bad
setting does, naming the name: the setting is wrong, and no host is
missing. The adapter host's unit carries the four when `bootstrap.sh`
writes them on it; the host then loads them when it starts, the
certificate and its key as systemd credentials, stops with exit 78 when
one is missing or malformed. With an upstream named the host sends
through it, over the pinned mutual TLS those files hold, the requests
its adapters make, the token mint the factory asks for, and the code of
a person's sign-in to the plugins' views; with
`direct` it sends nothing to an upstream. The gateway holds the App's
client secret and trades the code with it, so the factory needs no
secret of its own for the sign-in. A code works once, and the host sends
it once: after a failed sign-in the person signs in again. Signing in to
the workshop goes this way too. The adapter host's log names the cause:
`sign-in: upstream request unformed` comes from an industry too old to
know the exchange, which has to be upgraded, and `sign-in: upstream does
not serve it` from one that holds no sign-in client, where the App's
client id and client secret are set in the industry's secrets. A token
that only reads files is minted on the adapter host of the settings
repository alone, and for that repository alone.

- `tehas api --json` has the words `adapter-upstream` and
  `adapter-upstream-login` in `features`.
- A value of a shape its row refuses stops every command with exit 78 and
  names the setting.
- `TEHAS_ADAPTER_UPSTREAM` is `https://<host>` or `https://<host>:<port>`:
  a host name in lower case of 1 to 253 bytes, labels of 1 to 63, its last
  label neither all digits nor `0x` with only hex digits after it, so no IP
  address in any spelling (the rule holds the shape, not the route:
  `https://localhost` and `https://gw.localhost` are names it takes, and
  many resolvers send them to the loopback address without a lookup; the
  pins still bind the target); a port from 1 to 65535 with no leading
  zero; and nothing after it.
- `TEHAS_ADAPTER_UPSTREAM_SPKI` is one or two sha256 pins of the
  upstream's server key, 64 lower case hex characters each, one space
  apart and never the same twice.
- `TEHAS_ADAPTER_UPSTREAM_CERT` is the absolute path of the client
  certificate the adapter host presents to the upstream; an empty value
  is the same as unset, and a value that is not an absolute path stops
  every command with exit 78, naming the setting.
- `TEHAS_ADAPTER_UPSTREAM_CERT_KEY` is the absolute path of that
  certificate's key; an empty value is the same as unset, and a value
  that is not an absolute path stops every command with exit 78, naming
  the setting. Each `/` part of the path is one or more ASCII letters,
  digits, dots, dashes and underscores, and the value holds no `..`
  anywhere, so a path with a space, an empty part, a double slash or a
  bare `/` is refused.
- An upstream named without its pins stops every command with exit 78,
  naming both settings.
- Pins with no upstream named stop every command with exit 78, naming
  both settings: an unset, empty or `direct` `TEHAS_ADAPTER_UPSTREAM`
  names no upstream, and an empty `TEHAS_ADAPTER_UPSTREAM_SPKI` is the
  same as unset.
- An upstream named without `TEHAS_ADAPTER_UPSTREAM_CERT` or
  `TEHAS_ADAPTER_UPSTREAM_CERT_KEY` stops every command with exit 78,
  naming the upstream and the missing setting. With no upstream named,
  either of the two without the other stops every command with exit 78,
  naming both.
- With an upstream named the load needs no `TEHAS_ADAPTER_APP_ID`: the tokens
  named above are minted through the upstream, asked of the adapter host
  through the mint port. With no upstream named it is still needed, and
  nothing else about the App path changes on the upstream one. An upstream
  `tehas setup` run takes the same hygiene as the App one, and goes further:
  every token and credential setting of the person's in the environment and
  in gh's and git's own config is dropped before any gh or git child of the
  run starts, the run names those children an empty netrc so `~/.netrc` is
  not read, and its gh and git children and the git children of its
  checkout get a HOME of the run's own, an empty directory of mode 0700
  under the state
  directory with a link at the name refused, so those children read no home
  of the person's, no `~/.netrc` of theirs and no git or gh config of
  theirs, and git over https asks only the factory's credential helper, so
  it fails rather than use a login of the person's without the token minted
  through the upstream. The run starts no gh. Neither the run, the first
  install of `install.sh` nor `tehas update` makes labels on `TEHAS_REPO`:
  with an upstream named this release leaves the labels out, and industry
  create and upgrade make the labels. The run and the update say their skip,
  and `install.sh` says it when its first install ends well.
- The word `adapter-upstream-login` says the load reads a `TEHAS_BOT_LOGIN`
  line of instance.env when an upstream is named: its value must be
  `<slug>[bot]`, the slug letters, digits and single hyphens, up to 39, and
  it gives the bot's and the millwright's login in place of
  `state/github/login`, where `TEHAS_MILLWRIGHT_APP` still wins for the
  millwright. A value of another shape stops every command with exit 78,
  naming the setting and never echoing the value. With an upstream named
  and no line, `state/github/login` answers only when its non-empty
  first line holds a login of that shape, and a command's load then
  says on stderr that the factory acts as the login the App wrote to
  that file until its manager writes the line. Any other non-empty
  first line gives the factory no bot and nothing is refused for it: a
  command's load then says on stderr that the file holds no login of
  the adapter's app and that the factory acts as no bot until its
  manager writes the line, naming the setting and the file and never
  the value. An absent file, and one whose first line is empty, stay
  quiet.
- The hosts the adapter's egress refuses and each plugin's origin are
  [adapter-egress](#adapter-egress), still being built.
- `bootstrap.sh root` and `plugins`, and the release installer, take
  `--upstream`, `--upstream-spki`, `--upstream-cert` and
  `--upstream-cert-key`, each at most once, all four together and held
  to the rows' shapes (64 otherwise), or `--upstream direct` alone for
  none, and the adapter host's unit
  `tehas-ad-<id>.service` then carries
  `Environment=TEHAS_ADAPTER_UPSTREAM=<url>`,
  `Environment="TEHAS_ADAPTER_UPSTREAM_SPKI=<pins>"`,
  `LoadCredential=upstream-cert:<path>` and
  `LoadCredential=upstream-key:<path>`. `bootstrap.sh` exits 78, before
  any change, for a certificate or key source that does not end at a
  regular file root can read, when a link met on the way, a directory the
  path passes through or the file is not root's, when such a directory or
  the file is writable by its group or others, or when the key's file has
  a bit for its group or others. `install.sh` exits 78, before it changes
  anything, when it cannot read that unit or when the unit and
  instance.env differ on any of the four (`direct` and no line are the
  same). Like the two scripts and their statuses, the options, the
  unit's lines and these exits are not contract.
- No command, no label, no `--json` field of another command, no MCP tool,
  no unit of its own, no program.

### adapter-egress

Building. The hosts the adapter's egress refuses and each plugin's origin:
reserved under `adapter` since 2.0, and part of `adapter-upstream` until it
shipped. Its switch `TEHAS_ADAPTER_EGRESS` is off by default;
`TEHAS_ADAPTER_EGRESS` set to `on` or `1` stops every command with exit 78
and says `adapter-egress` is still being built, and `off` or `0` loads.

- `tehas api --json` has `"adapter-egress": false` in `flags`, and no word
  `adapter-egress` in `features`.
- The switch's row in `api/settings-rules.json` is marked
  `"building": true` too, and is not contract.
- The settings `TEHAS_ADAPTER_EGRESS_DENY` and `TEHAS_PLUGIN_ORIGINS_<NAME>`
  are in `api/settings-rules.json`, marked `"building": true`, but they are
  not contract: a line that gives one a value stops every command with exit
  78 and names `adapter-egress`. A malformed `TEHAS_ADAPTER_EGRESS_DENY` is
  refused as malformed first.
- No command, no label, no `--json` field of another command, no MCP tool,
  no unit, no program.

### work-orders

Building, from 2.1. The work order an industry gives a cycle, carried by
the factory and never made or resolved by it. 2.1 has the shape only:
nothing fills it yet, and the feature stays building until a later minor
fills it. Off by default; `TEHAS_WORK_ORDERS=on` stops every command with
exit 78 and says `work-orders` is still being built.

- `tehas api --json` has `"work-orders": false` in `flags`, and no word
  `work-orders` in `features`.
- An optional `workOrder`, the canonical lowercase text of a version 7
  UUID as `api/work-order.schema.json` says, is named in the payloads of
  `cycle.started`, `cycle.ended`, `cycle.parked`, `question.asked`,
  `change.offered`, `change.merged` and the gate `cycle.started` before, in
  `running` and `last` of `tehas status --json`, in the lines of `tehas
  history --json` and `tehas export --json`, and in the answers of
  `factory_status`, `factory_issue`, `factory_sessions`, `factory_session`
  and `factory_events`. Nothing writes it, so every reader meets it left
  out. The envelope's `api` stays 1.
- None of it is on the surface list until the release that ships the
  feature, which adds the lines to the `api/surface-2.<n>.txt` of that
  minor. No command, no label, no MCP tool, no unit, no program.

### remote-runner

Building, for 2.1. The runner commands hand a prepared attempt to a runner
outside the factory: a caller with the factory's user takes an attempt, says
where it is, and hands back its result, and the factory keeps its queue, its
attempts, the fence and the attempt's tokens. 2.1 holds their shapes only:
nothing offers, takes or runs an attempt. Off by default;
`TEHAS_REMOTE_RUNNER=on` stops every command with exit 78 and says
`remote-runner` is still being built.

- `tehas api --json` has `"remote-runner": false` in `flags`, and no word
  `remote-runner` in `features`.
- The settings `TEHAS_PLACEMENT` (`local`, which an instance that sets none
  is, `remote` or `local-then-remote`), `TEHAS_REMOTE_ROOM`,
  `TEHAS_LOCAL_SLOTS` and `TEHAS_REMOTE_CHECKIN_S` are in
  `api/settings-rules.json`, marked `"building": true`, but they are not
  contract: a line that gives one a value stops every command with exit 78
  and names `remote-runner`.
- `tehas remote offers`, `take`, `download`, `token`, `check-in`, `result`
  and `stopped` are rows of `api/commands.txt` marked
  `building=remote-runner`. Each reads its arguments, 64 for a bad one, and
  exits 78. `tehas help remote` prints its text, and the list of `tehas
  help` does not name it. An attempt is named by its cycle id and an offer
  by its blueprint.
- `api/remote-offers.schema.json`, `api/remote-attempt.schema.json`,
  `api/remote-token.schema.json`, `api/remote-check-in.schema.json`,
  `api/remote-hold.schema.json`, `api/remote-result.schema.json` and
  `api/remote-state.schema.json`, with their samples, are the objects the
  commands will print and read, and the types of `console/ports/src/remote.rs`
  read and write them. Their shapes are frozen at 2.1.0 and only added to
  after it, though the feature is still building.
- No label, no `--json` field of another command, no MCP tool, no unit, no
  program, no event.

### read-interface

Shipped in 2.4. A factory answers programs that read it with plain JSON
over HTTPS, on a port of its own beside the MCP server's. Read only: no route
changes anything. This section names what it has, and
[The read interface](/read-interface) how it is used (the routes are in
[api/openapi.yaml](https://github.com/tehas-app/tehas-factory/blob/main/api/openapi.yaml)).

- `tehas api --json` has the word `read-interface` in `features`: it says that the
  release has the interface. `read-interface` in `flags` says whether this factory has
  it on.
- The setting `TEHAS_READ_SERVER`, `on` or `off`, off when unset, of the host in
  `~/.config/tehas/env`.
- The port 8083, on the address `TEHAS_HOST_ADDR` names, else the loopback.
  TLS 1.3 only, and nothing answers over plain HTTP. Every answer, a refusal
  too, has a `Content-Length` and is never sent in chunks, so a reader sees one
  that was cut.
- The unit `tehas-read.service`, which runs `read serve` of `tehasbot`, and
  the program `tehas-read`.
- `tehas read-key make`, `list` and `remove`, `tehas read-cert show`, `make` and
  `switch`, and `tehas read confirm`. The commands need no settings and do not ask
  whether the interface is on.
- `state` in what `tehas read-cert show --json` prints: whether the time that the
  server wrote last lets it open its port. `good` and `new` do. `old`, `ahead`
  and `missing` keep it shut until `tehas read confirm`, and `clock` until the
  system calls its clock synchronised. A reader that cannot connect asks here
  whether the port is shut for that.
- `checks.read` of the health file: `on`, `installed`, `answers`, `ends`,
  `reason` and `closed`.
- `state` of a key in what `tehas read-key list --json` prints: `good`, `ended`,
  `unknown`, `removed` or `closed`. Only `good` is good, and a reader takes a
  key with a word that it does not know as not good.
- `closed` there and in `checks.read`: `{word, step}`, only while no key is good
  because the kept log of the keys has lost lines. `word` is from a fixed list,
  today `log-lost`, and `step` is the command to use. A reader goes by the word,
  and takes one that it does not know as closed.
- `unlisted` in what `tehas read-key list --json` prints: `{word, step, ids}`,
  only while the kept log has a key that was not taken out and the list does not hold,
  so that an older list put back could open it. `word` is `list-lost`, there is no
  list, or `list-short`, it lacks such a key. `ids` has at most 8 of these keys for the
  `<id>` of `step`, and is left out with `list-lost`. The keys of the list are what their
  `state` says. The exit status stays 0.
- `api/openapi.yaml` and the schemas
  `api/read-*.schema.json` of the answers, the refusals and the commands'
  objects.

| Route | Parameters | Right | Schema | Same facts as |
| --- | --- | --- | --- | --- |
| `GET /v1/status` | | `status` | `read-status` | `factory_status` |
| `GET /v1/issues` | `stage` | `status` | `read-issues` | `factory_issues` |
| `GET /v1/endings` | | `status` | `read-endings` | `factory_endings` |
| `GET /v1/events` | `after`, `limit` | `events` | `read-events` | `factory_events` |
| `GET /v1/decisions` | `limit` | `events` | `read-decisions` | `factory_decisions` |
| `GET /v1/runs` | `issue`, `kind`, `outcome`, `failureKind`, `how`, `image`, `tehasVersion`, `rukasVersion`, `limit`, `before` | `runs` | `read-runs` | `factory_sessions` |
| `GET /v1/runs/{id}` | | `runs` | `read-run` | `factory_session` |
| `GET /v1/issues/{n}/stop` | | `runs` | `read-stop` | `factory_park` |
| `GET /v1/runs/{id}/logs/{file}` | `offset`, `bytes` | `logs` | `read-log` | `factory_log` |

`GET /v1/issues/{n}/stop` says an outage of the model's provider twice: as
`providerOutage`, the name that a run has for it, and as `provider`. The two are always
the same. `provider` is deprecated and goes in 3.0: read `providerOutage`.

A key is sent as `Authorization: Bearer <key>`. It has one or more of the four
rights, none of which includes another, and an end date. A refusal is
`application/problem+json` with `type`, `title` and `status`. `type` is
`urn:tehas:factory:<kind>`, and a reader decides by the status and the kind:

| Status | Kinds |
| --- | --- |
| 400 | `bad-request`, `bad-parameter`, `old-marker`, `past-end` |
| 401 | `no-key`, `key-ended` |
| 403 | `no-right`, `browser` |
| 404 | `no-route`, `no-run`, `no-log`, `no-stop` |
| 405 | `method` |
| 408 | `slow` |
| 413 | `log-too-large` |
| 429 | `too-many` |
| 431 | `head-too-large` |
| 503 | `no-source`, `busy` |

## Exit statuses

A status means the same in every public command, but for the exceptions a
command's table below names:

| Status | Meaning |
| --- | --- |
| 0 | done |
| 1 | failed: a call, a read or a write did not succeed |
| 3 | the command worked and the answer is no, or not yet |
| 64 | a bad argument |
| 78 | settings missing or malformed, or a feature that is off |
| 141 | standard output closed before the command finished printing |

The exceptions: a command whose work is a session or a cycle (`tehas work`,
`tehas plan`, `tehas dev`) passes on that run's own status and has statuses of
its own, listed with the command, and `tehas mcp` exits 0 when `TEHAS_MCP` is
off, so that the unit that runs it stays stopped rather than failed. Each command's tables below say
which of these it uses and when. The constants are in
`console/core/src/exit.rs`. Every command exits 141, with nothing on standard
error, when its reader goes away, as in `tehas status | head -1`.
tehas-forge, a container's program, has [statuses of
its own](/tools-adapter#tehas-forge).

### tehas status

| Status | When |
| --- | --- |
| 0 | The factory is taking work or is paused (`pass`, `warn`) |
| 3 | It is not (`fail`), the health file is older than ten minutes, or there is no health file yet |
| 64 | An argument other than `--json` |

### tehas api

| Status | When |
| --- | --- |
| 0 | Printed |
| 64 | An argument it does not know |
| 78 | The settings are missing or malformed |

### tehas version

| Status | When |
| --- | --- |
| 0 | Printed, also when the release or the commit is not known |
| 1 | Neither `TEHAS_HOME` nor `HOME` is set |
| 64 | An argument |

The command loads no settings, so it has no 78.

### tehas disk

| Status | When |
| --- | --- |
| 0 | Printed, and with `--publish` written |
| 1 | The published file could not be written |
| 64 | A bad argument |
| 78 | The settings are missing or malformed |

### tehas top

| Status | When |
| --- | --- |
| 0 | Where the console is installed, with any words after it: from 2.4 the command shows nothing and says so in one line on standard error. `tehas status` shows the factory, its queue and its cycles, `tehas console <issue>` one cycle, and the system's own `top` the load of the host. The name goes in 3.0 |
| 78 | Where the console is not installed: run `install.sh` |

### tehas console

| Status | When |
| --- | --- |
| 0 | The lines of the issue's console file printed |
| 1 | There is no console file of that issue, or the system has no home for the account and `HOME` is not set: then it shows nothing |
| 64 | A bad argument, or neither `TEHAS_HOME` nor `HOME` is set. It loads no settings, so there is no 78 |

### tehas history

| Status | When |
| --- | --- |
| 0 | Printed, also with nothing to list |
| 1 | The state store did not answer (busy); nothing is printed |
| 64 | An argument it does not know |
| 78 | The settings are missing or malformed, or the state store is not installed or cannot be used |

### tehas export

| Status | When |
| --- | --- |
| 0 | Copied, also with nothing to copy |
| 1 | The state store did not answer, which copies nothing, or a cycle could not be written, which the others are copied without |
| 64 | A bad argument, an export into the factory's own home, or a directory that cannot be made |
| 78 | The settings are missing or malformed, the file of models cannot be read, or the state store is not installed or cannot be used |

### tehas state

| Status | When |
| --- | --- |
| 0 | Done |
| 1 | Refused or failed: a store that does not check, a running factory for `pack` or `load`, a copy whose name is taken |
| 64 | A bad argument |
| 78 | The settings, the release or the state store are missing or malformed |

### tehas analytics

| Status | When |
| --- | --- |
| 0 | Printed or written |
| 1 | The analytics program is not installed, the database cannot be read, or `<file>` exists or cannot be made |
| 64 | A bad argument |
| 78 | The settings are missing or malformed, or `TEHAS_ANALYTICS=off`; nothing is written |

### tehas limit

| Status | When |
| --- | --- |
| 0 | Shown, set or cleared |
| 1 | The limit file could not be written or removed, or its lock was held for more than 10 seconds; the limit is as it was |
| 3 | An `--if-set` condition did not match; the current limit is printed, and nothing is written, no event is raised and no poll is asked |
| 64 | A bad argument; nothing is written |
| 78 | The settings are missing or malformed; nothing is written |

From v2.5.0, `tehas limit set --if-set TIME` writes only when the limit there
has that `set`, and `--if-set none` writes only when there is no limit. A
renewal that moves only `until` keeps its `set`. A limit without a readable
`set`, and an unreadable limit, match no condition. The read, comparison and
write are one locked step with `set`, `clear` and `drain`.

### tehas config

| Status | When |
| --- | --- |
| 0 | Written, and a poll is asked for; or instance.env already said so, and nothing is written |
| 1 | instance.env could not be read or written; it is as it was |
| 64 | A bad argument, or a name `tehas config set` does not set; nothing is written |
| 75 | Nothing is written, and the same command may pass later: the container ceiling would fall while cycles run, or instance.env changed while the command ran |
| 78 | The settings, a value, the file as it would be, or the slice's room refused it; nothing is written |

### tehas order

| Status | When |
| --- | --- |
| 0 | Shown, set or cleared |
| 1 | The state store refused the change or did not answer |
| 64 | A bad argument; nothing is written |
| 78 | The settings are missing or malformed, or the state store is not installed or cannot be used; nothing is written |

### tehas blockers

| Status | When |
| --- | --- |
| 0 | Shown |
| 1 | The record of the last poll is there and cannot be read |
| 3 | No poll has recorded its holds yet |
| 64 | An argument other than `--json` |
| 78 | The settings are missing or malformed |

### tehas start

| Status | When |
| --- | --- |
| 0 | Approved, withdrawn, or nothing to withdraw |
| 1 | The adapter did not answer, or the state store refused or is not installed |
| 3 | The code host has no open issue of that number: none, a pull request or a closed issue. Nothing is recorded |
| 64 | A bad argument; nothing is written |
| 78 | The settings are missing or malformed; nothing is written |

### tehas answer

| Status | When |
| --- | --- |
| 0 | The answer is recorded |
| 1 | The state store refused or is not installed |
| 3 | No question of that kind waits on the issue, or the question does not offer that option. Nothing is recorded |
| 64 | A bad argument; nothing is written |
| 78 | `--by` may not authorise work, or the settings are missing or malformed; nothing is written |

### tehas phase

| Status | When |
| --- | --- |
| 0 | The held issue is lifted, or nothing held the issue |
| 1 | The kept book could not be written; the book is as it was |
| 64 | A bad argument; nothing is written |

### tehas question

| Status | When |
| --- | --- |
| 0 | A question waits, and it is printed; or, with no issue, the list is printed, an empty one too |
| 1 | The state store refused or is not installed |
| 3 | No question waits on the issue |
| 64 | A bad argument |
| 78 | The settings are missing or malformed |

### tehas read and tehas read-cert and tehas read-key

The commands of [the read interface](#read-interface). The statuses are the same while `TEHAS_READ_SERVER` is off:

| Status | When |
| --- | --- |
| 0 | Done; also a key that is not there to remove, and a certificate that is served already |
| 1 | A file could not be read or written, also the answer itself, a pin fits no waiting certificate, or `read-key make` finds the keys closed |
| 64 | A bad argument |
| 75 | Another command held the lock of the folder for too long; nothing was written, and the same command may pass later. `read-key remove --all` alone has done something: it takes the list of keys away without the lock, says whether that shut every key, and is to be run again |
| 78 | The home of tehas is not named |

### tehas remote

Building ([remote-runner](#remote-runner)): while it builds every
subcommand exits 64 or 78. The statuses it keeps for the release that ships
it, in the constants of `exit::remote`:

| Status | When |
| --- | --- |
| 0 | Done |
| 3 | The attempt is not current: final, superseded or unknown. The caller stops and keeps nothing of it |
| 4 | `take`: nothing to take |
| 5 | `token`: too early for a renewal |
| 64 | A bad argument |
| 65 | `check-in` and `result`: the input on standard input does not fit its schema |
| 69 | A service the factory needs is unavailable: the code host, for a token |
| 75 | The attempt store is busy; the same command may pass later |
| 78 | The feature is off or still being built, or the settings are missing or malformed |

### tehas refresh

| Status | When |
| --- | --- |
| 0 | The request is written |
| 1 | The read of GitHub failed, took more than 20 seconds or named no pull request, or the adapter cannot run now, which writes nothing; or the request could not be written |
| 3 | It is not a pull request the factory refreshes, or it does not conflict; nothing is written |
| 64 | No `--pr`, or N is not a whole number above 0 |
| 78 | The settings are missing or malformed, or `tehas-dispatch` is not installed or cannot run |

### tehas drain

| Status | When |
| --- | --- |
| 0 | No cycle is running: none holds its lock, and the state store has none without an end |
| 1 | The limit could not be written, or its lock was held for more than 10 seconds; nothing is printed on standard output and nothing is waited for |
| 3 | Some still are at the end of the wait, a poll held its lock for the whole of it, the state store has a cycle without an end whose lock nobody holds, or which cycles run could not be read. The answer is printed |
| 64 | A bad argument; nothing is written |
| 78 | The settings are missing or malformed |

### tehas freeze and tehas thaw

| Status | When |
| --- | --- |
| 0 | The freeze or the thaw is asked, or there is nothing to do |
| 1 | The request could not be written or removed |
| 64 | A bad argument |
| 78 | The settings are missing or malformed |

### tehas pause

| Status | When |
| --- | --- |
| 0 | The host is paused |
| 1 | The flag could not be written; the host is not paused by this command |
| 64 | A bad argument, a reason without `--reason` among them |
| 78 | The settings are missing or malformed, or there is no console to run |

### tehas resume

| Status | When |
| --- | --- |
| 0 | The flag is gone, removed or never there |
| 1 | A name of the flag could not be removed, or is not this account's to remove |
| 64 | Any argument |
| 78 | The settings are missing or malformed, or there is no console to run |

### tehas stop

| Status | When |
| --- | --- |
| 0 | The cycle is stopped and its leftovers are gone, or there was nothing to do |
| 1 | systemd or docker did not answer, the cycle still holds its lock, a process that is no cycle of the issue holds it, a finish of the issue is at work, a stop or a removal failed, the number is not an issue (a pull request's, or no item's), the label could not be read or taken off, `needs-human-attention` could not be put on, or the state store could not be read or written |
| 64 | No issue number, one that is not a positive number, or an argument it does not know |
| 78 | The settings are missing or malformed, or the state store is not installed or cannot be used |

### tehas host-message

| Status | When |
| --- | --- |
| 0 | Done |
| 1 | The list could not be read or written, or another run held the lock |
| 64 | A bad argument, or one item over the limit; nothing is written |
| 78 | The settings are missing or malformed; nothing is written |

### tehas dispatch

| Status | When |
| --- | --- |
| 0 | The poll ran, or there was nothing to do, or `--soon` wrote its file |
| 1 | A call to GitHub failed or could not be read, the adapter cannot run now, the state store could not be read, systemd cannot load the cycle unit, a cycle could not be started, or `--soon` could not write its file |
| 64 | An argument it does not know; no poll |
| 78 | The settings are missing or malformed, or the dispatcher or the state store is not installed or cannot be used |

### tehas wake

| Status | When |
| --- | --- |
| 0 | The poll is asked for |
| 1 | `state/dispatch.again` could not be written |
| 64 | An argument other than `--json`; nothing is written |
| 78 | The settings are missing or malformed; nothing is written |

### tehas preview

| Status | When |
| --- | --- |
| 0 | Shown |
| 1 | Neither `TEHAS_HOME` nor `HOME` is set, or `live/previews.json` cannot be read or parsed |
| 3 | The previews have not written the list yet |
| 64 | An argument other than `--json` |

The command reads a file of the home and loads no settings, so it has no 78.

### tehas epics

| Status | When |
| --- | --- |
| 0 | The epics are printed |
| 1 | GitHub gave no whole answer |
| 64 | An argument other than `--json`; nothing is printed |
| 78 | The settings are missing or malformed; nothing is printed |

### tehas work

`tehas work` passes on the runner's own status when the runner ran and wrote
its result, and has statuses of its own beside them. Here 3 is tehas's own
"the sandbox cannot push", not the common "no".

| Status | When |
| --- | --- |
| 0, 10, 11, 20, 21, 30, 40 | The runner's: merged, handoff, handoff for clarification, aborted, interrupted, crash or its own time limit, refused to start |
| 2 | The cycle was stopped as stalled or at the time limit, or the runner ended without a result |
| 3 | The sandbox cannot push to the repository; no cycle was started |
| 4 | No cycle was started: the approval, the issue's text or an attachment did not hold |
| 5 | A cycle of the issue is running already; nothing was touched |
| 64 | Not an issue number, a bad option, no bot token or no git identity |
| 78 | The settings are invalid, or the host or the image cannot run the cycle; no cycle was started |
| 137 | The container was killed while the cycle ran |

### tehas plan

| Status | When |
| --- | --- |
| 0 | The turn ended with something to say or ask, or it filed |
| 1 | No token came for the turn; nothing ran |
| 2 | The runner failed, ran out of time, refused the turn, said and asked nothing, or its outcome could not be written down |
| 4 | An image or file the issue links could not be fetched; nothing ran |
| 6 | The turn waited for its token, and meanwhile the issue was closed, held or taken back, or the epic its approval came from was; nothing ran, and the dispatcher ends the session with no label for a person and no comment |
| 64 | A bad argument, no bot token or no git identity; nothing ran |
| 75 | Another planning turn of the issue is running, or the turn waited for its token, and meanwhile the factory was paused or limited, or the issue, its epic or the session's record could not be read; nothing ran, and the same command may pass later. The dispatcher runs its own turn again at a later poll |
| 78 | The settings are invalid, or the host or the image cannot run a planning turn; nothing ran |

### tehas dev

| Status | When |
| --- | --- |
| any | The session's own, as Docker reports it |
| 1 | `--disposable`: the branch could not be fetched from the product's remote, or with `--login` GitHub could not be asked whose the token is; nothing made, no container |
| 4 | With `--issue`: an image or file the issue links could not be fetched; no container |
| 64 | A bad argument, no bot token or no git identity; with `--login`: no `--disposable`, no token given for the login in time, or a token GitHub does not take as the login's; no container |
| 74 | `--disposable`: the session ended and what it leaves could not all be removed |
| 78 | The settings are invalid, the host cannot run the session, `--disposable` names a kept clone, a session without it names what a disposable one left, `<name>.disposable` is not a regular file, or with `--login` a session that acts as the login is open; no container |

### tehas index

| Status | When |
| --- | --- |
| 0 | The index was built, or was already current |
| 1 | The sandbox image is missing, or the indexer failed or did not finish in time |
| 3 | Not yet: a cycle is running, another index run holds its lock, or a poll held the dispatcher's lock for the whole wait; nothing was done |
| 64 | An argument it does not know |
| 78 | The settings are invalid, the checkout is no clone of `TEHAS_REPO`, or the host cannot run it; nothing was done |

### tehas plugin

| Status | When |
| --- | --- |
| 0 | The list was answered, `views` with a plugin left out among it, or `check` found the folder keeping the rules. `take`: the commit is in the plugin's store whole, taken now or there already. `disable` and `remove`: done, where `remove` says so when the plugin's own data is not deleted yet, or `disable` of a plugin that is on the off-list already, which it turns off where the host still serves it. `update`: written and applied, there already, or nothing newer to go to. A plugin on the off-list is moved and stays off. `enable`: written and applied, written with plugins off until now, which the answer says, or on in the settings already. While a release holds the feature the list shows the adapter's row and each plugin `off` with the reason, and runs no plugin |
| 1 | `check` could not write its answer. `take`: the host failed, such as a full disk or git not starting; the pack was not judged, and nothing of it was kept. `disable` and `remove`: the host failed; the line on standard error says whether the settings are written. `update`: the same, or the repository did not answer or has no such tag, or the plugins' step refused this plugin; another plugin refused is told and no failure. `enable`: as `update` |
| 3 | `check` refused the folder: a rule of the manifest, a skill's text or `dist/` broken, or the folder holds no manifest that can be read. `take` refused the pack, git stopped by its memory limit among the reasons, and kept nothing of it: the same pack is refused again. `disable` and `remove`: `--yes` names another commit than the one that runs, or no grants line names that one; nothing was written. `update`: the version is refused, `--yes` names another commit, or an ask is added or the model's tokens go up with it, `--tokens` names more than the plugin asks for or a plugin that does not ask for the model, or the repository has no final release to go to, or with `--tokens` none newer; nothing was written. `enable`: the same, its manifest gives no name that can be used or one that another plugin has, or `--yes` and other plugins would start |
| 64 | An argument it does not know. `take`: a name or a commit of another shape. `disable`, `remove` and `update`: the same, or a name `TEHAS_PLUGINS` does not hold. `enable`: an address that `TEHAS_PLUGINS` does not take, or a plugin that is on already at another version, with other tokens or not granted yet |
| 75 | `take`: an update, another `take`, or one of the other verbs that write is running, or the 120 seconds were over; nothing of the pack was kept, and the same command may pass later. `enable`, `disable`, `remove` and `update`: nobody said yes, an update, a `take` or another of the four is running, or `instance.env` changed meanwhile; nothing was written |
| 78 | The feature is held off and the verb needs it: `review`, `skills`, `views`, `take`, `disable`, `remove`, `update` and `test`; `enable` where this release does not turn plugins on; `enable`, `disable`, `remove` and `update`: another program writes this factory's settings, or the settings they would leave are refused; nothing was written; `take`: the settings pin no plugin of that name, or pin it at another commit; the settings are missing or malformed, `TEHAS_PLUGIN=on` among them; or `TEHAS_HOME` is not set and the verb reads it |

`tehas plugin check <dir> --json` answers with one object,
`api/plugin-check.schema.json`:

| Field | What it holds |
| --- | --- |
| `api` | The version of this answer: 1 |
| `dir` | The folder as it was given |
| `name` | The plugin's name from its manifest, null when the manifest could not be read |
| `asks` | The manifest's asks, empty without a manifest that can be read |
| `manifest_sha256` | The sha256 of the manifest file |
| `dist_sha256` | The sha256 of `dist/`, null when the manifest could not be read |
| `refusals` | Each rule the folder breaks, empty when it keeps them all |
| `left` | Each check the command cannot do itself, in the words of the answer |

`name` and `dist_sha256` are null only when the manifest file is there and
cannot be read. When there is no manifest file at all, or the path is not a
folder, the command exits 3 and prints no answer, even with `--json`.

### tehas setup

| Status | When |
| --- | --- |
| 0 | Done |
| 1 | A check or a step failed, a product check among them |
| 64 | An unknown option, or app or upstream options that do not go together, or an upstream option given twice or with an empty value |
| 78 | A setting is missing, malformed or differs without `--force`, a step stopped on its settings (78 from `install.sh`), or there is no console and no checkout to build one |

### tehas update

| Status | When |
| --- | --- |
| 0 | Updated, or already up to date |
| 1 | The update failed: another update holds the lock, the checkout or the release cannot be moved, a step or `install.sh` failed or timed out, systemd did not reload the units, the image could not be moved; or `--check` found something an update does not fix (the host's tools, the slice, root's copy of the command, the tests), or the sandbox build's own check failed |
| 3 | `--check` found something to update and nothing an update does not fix: a checkout behind, a release to switch to, files that differ, steps left over, or a pi-rukas commit the image is not on |
| 64 | A bad argument or a combination it refuses |
| 69 | install.sh stopped on the carry of the old control issue's pause: a read that failed wrote the host pause flag (fail closed) before any program was copied, or the flag or its marker could not be written (nothing was installed, no unit was started or restarted, and the next run reads again); an issue that is not there, and a setting that names no issue, are marked and passed over; `tehas update --pending` stops with it too until the carry has had its one |
| 75 | `--pending`, behind an adapter upstream, when the ids of the accounts are still owed and no adapter host answered to mint a token through the upstream: nothing was recorded and no follow-up ran; run it again once the adapter host answers |
| 78 | The settings are missing or malformed (a setting 2.0 refuses among them), a login cannot be resolved or its id changed, the adapter host refused the mint through the upstream, git's identity of the bot could not be written or is half set, the industry before this host does not know the questions of the version to switch to (nothing is switched: update the industry first), or there is no console or no platform to update from. When an upstream is named and the ids of the accounts are owed, `--pending` first records them and the pin through the upstream's mint and gives git the bot's identity, keeping one that stands; it can then end 78 as `tehas update` does, a refused mint among them |

The update's plugins step asks each signing repository the release names for the signed vetted list and its signature. Nothing of it changes these statuses: a list that does not arrive is said nothing of, unless the release has `plugins.json` alone, which is said, one that arrives and fails a check is discarded and said with its reason, and the update exits as above. This release accepts no fetched list, as it has no signature check: it discards each one that arrives, and a list can be accepted only from the release that has the check.

### tehas labels

| Status | When |
| --- | --- |
| 0 | Every label is there and every granting label is pinned |
| 1 | A label could not be made or, with an upstream named, is missing from the repository; the labels could not be read; a granting label could not be pinned or is not the pinned one; or the adapter cannot run now |
| 64 | Any argument |
| 78 | The settings are missing or malformed |

### tehas check-product

| Status | When |
| --- | --- |
| 0 | Every check passed |
| 1 | The sandbox could not be run |
| 3 | A check failed; each failure is a `FAIL` line |
| 64 | A bad argument |
| 78 | The settings are missing or malformed, or with `--sandbox` the slice cannot be used |

### tehas init-product

| Status | When |
| --- | --- |
| 0 | The pull request is open, or nothing is missing |
| 1 | git or gh failed, or the branch is already on origin |
| 64 | A bad argument |
| 78 | The settings are missing or malformed, or the checkout is not a clone of `TEHAS_REPO` |

### tehas mcp

| Status | When |
| --- | --- |
| 0 | The server ended, or it is off, or a key was printed |
| 1 | The binary or the image is missing, a network named `tehas-mcp` lets the container out, or `~/tehas/mcp` cannot be made |
| 64 | An unknown argument |
| 78 | The settings, `TEHAS_MCP` or the lists of keys are malformed |

### tehas adapter check

| Status | When |
| --- | --- |
| 0 | The check passed |
| 1 | No token could be had, the app is not installed here on `TEHAS_REPO`, the installation lacks a permission the cycle needs, the store is under the site limit lock, or the adapter cannot run now; and `tehas github writes` and `tehasbot github-writes`, whose command left with the built in GitHub code: they answer exit 1 with the plain reason that the operator adapter makes the writes |
| 64 | An argument it does not know |
| 78 | Settings that are missing, malformed or name no app; or the answers all passed while the instance owed the adapter host's unit, which the check named beside them (tehas-app/tehas-factory#5605). The check also reads the running processes of the adapter host and of the plugin operator, and ends 78 when one is without `NoNewPrivileges`, or the operator without `PrivateNetwork`, which its unit names, or when the operator ended at its start for that while plugins are on, or when the adapter host is down as the host refused the mounts its unit names (status 226); it says root's step where that mends it, and otherwise what the host has to allow. Any other unit with no process is said and changes no status, and so is what a process's mounts do not show of `ProtectProc`, `ProtectKernelTunables` and `ProtectControlGroups`. `tehas setup` goes on past this 78 |

### gh in the container of a cycle or a planning turn

With `TEHAS_GH=forge`, where `gh` is tehas-forge. A cycle's `gh pr ready N` and its
two reads of what a branch requires have the statuses of the plugin's `gh`, and 1
where nothing was sent.

| Status | When |
| --- | --- |
| 0 | Done; also a write that a read-only host did not make |
| 1 | Every other failure |
| 4 | The credential is no longer good |
| 5 | A list that is printed and lacks rows; the line on standard error counts them |
| 8 | Checks that have not ended |
| 10 | A line that is not served here: nothing was changed, and asking again does not help |
| 64 | A line outside the subset |
| 141 | Standard output closed before all was printed |

### tehasbot adapter-token

| Status | When |
| --- | --- |
| 0 | The token is printed, or the check passed |
| 1 | No token could be had, or the check found the app not installed or short of a permission |
| 3 | With `--release` alone: the app is not installed on `TEHAS_RELEASE_REPO` |
| 4 | With `--lend` alone: the code host refused the token, and the app's installation lacks one of its permissions |
| 5 | With `--session` alone: the upstream is busy, by its answer to this ask or to one less than a minute ago. The same ask may pass a minute later; every other ask ends 1 for it |
| 64 | An argument it does not know |
| 78 | The settings are missing or malformed, or name no app |

### tehas help

| Status | When |
| --- | --- |
| 0 | Printed |
| 64 | A command it does not know |
