---
title: A GitHub App for a factory
description: "Making the adapter's app a tehas factory acts as, instead of a machine user."
---

# A GitHub App for a factory

A factory acts as one identity: it labels, comments, pushes branches
and opens pull requests. That identity is **the adapter's app**, one app for
everything this factory does. A machine user (a second account with a
personal access token) is not used: github.com can suspend a user account that
automation drives hard, and then everything the account wrote is hidden and
every poll fails. That happened to tehas-tehas on 2026-10-24.

An app is not a user. Its installation tokens last one hour, reach only the
repositories it is installed on, and its writes show as `<slug>[bot]`. tehas
makes and renews the tokens itself: nothing on the host holds a long-lived
adapter token. The factory is named by one setting, `TEHAS_ADAPTER_APP_ID`. The
installation and the bot's login are looked up at the code host and kept in
`~/tehas/state/github`; they are not settings.

## Make the app with tehas setup

```bash
tehas setup --new-app
```

Setup prints one link. Open it in a browser signed in to the account that
should own the app: GitHub shows the app's name and permissions, filled in.
Press **Create GitHub App**. GitHub then opens a page whose address ends in
`?code=...&state=...`. Paste that address (or the code alone) at setup's
prompt. Setup turns the code into the app, writes the key to
`~/.config/tehas/adapter-app.pem` (mode 600) and the app's ID to `instance.env`
as `TEHAS_ADAPTER_APP_ID`, keeps the app's client id and client secret beside
the key for the plugins' sign-in, and prints the install link. Install the app on the
product repository. Setup waits up to 10 minutes for that, then goes on.

`--app-owner <login>` sets the organisation or user that owns the app (the
repository's owner by default) and `--app-name <name>` its name
(`<repository>-factory` by default; the slug of the name becomes the bot's
login). The code lasts an hour and works once. Run `tehas setup` again to
start over.

To use an app you already have, give its ID and key:

```bash
tehas setup --app-id <App ID> --app-key-file <downloaded>.private-key.pem
```

### The client, for the plugins' sign-in

A plugin's view is served only to a person the adapter says has access to the
repository, who signs in through the app's web flow
([the gate of the views](/tools-control#the-gate-of-the-views)). That needs
two things of the app: a callback URL and a client secret. `tehas setup
--new-app` sets the callback in the manifest when `instance.env` has
`TEHAS_DOMAIN`, and keeps the client id and secret the code host returns in
`~/.config/tehas/adapter-app.client-id` and `adapter-app.client-secret`, mode
600. With `TEHAS_EDGE_ONE_LEVEL=on` the name is `plugins-<sub>.<domain>`.

An app made before has neither. On the app's settings page, **General**:

1. Under **Callback URL**, add `https://plugins.<domain>/_auth/callback` and
   save.
2. Note the **Client ID**.
3. Under **Client secrets**, press **Generate a new client secret** and copy
   it into a file. GitHub shows it once.

Then, as the tehas user:

```bash
tehas setup --app-client-id <Client ID> --app-secret-file <file>
```

Setup checks the rest as on any run, and that the client id is the app's: the
code host names it in its answer for the app of `TEHAS_ADAPTER_APP_ID`. The
client id of another app is refused with 78, also with `--force`: setup names
the app and the app's own client id, and the given id where it has the form of
a client id, and writes nothing. An id that differs in letter case alone is
kept as the app spells it. Where the answer has no client id that can be read,
and always with an upstream named, where the industry holds the app, the pair
is kept and a line says that the client id was not checked. Before all that,
on every run, setup refuses with 78 a client id that is the given secret,
holds it or is a part of it, one in the form of a client secret, 40 hex
digits, and a client secret that has the form of a client id; it does not show
the values. Whether the secret is the app's is not checked, and it is sent
nowhere: a wrong one shows at the first sign-in. Then setup writes the two
files, mode 600.
Remove the file you copied the secret into. To replace a secret, run the same
with `--force`, then delete the old one under **Client secrets**: it is valid
until you do, and logs may hold it, which the mask no longer hides
([what the mask reads](/host#what-the-mask-reads)). Then restart the programs
that read the secret at their start: `systemctl --user try-restart
tehas-plugin-gate.service tehas-mcp.service`. Plugins has shipped and
lifted: the gate reads the two files, so nothing reads them until the
feature is on and the gate runs. With an upstream named the gate reads the
client id alone: the industry's gateway holds the client secret and trades
the sign-in's code with it ([adapter-upstream](/contract#adapter-upstream)).

[tehas setup](/tools-setup#tehas-setup) lists every step. Setup ends with
`tehas adapter check`.

## Make the app by hand

Do this on a host that was set up before the wizard, or to see what the wizard
asks for. In the organisation (or account) that owns the product repository:
**Settings, Developer settings, GitHub Apps, New GitHub App**.

| Field | Value |
| --- | --- |
| GitHub App name | `<product>-factory`, for example. Its slug becomes the bot's login, `<slug>[bot]` |
| Homepage URL | The product repository's URL. Nothing calls it |
| Callback URL | `https://plugins.<domain>/_auth/callback`, with the instance's `TEHAS_DOMAIN`, for the plugins' sign-in. Empty without a domain |
| Setup URL | Empty |
| Expire user authorization tokens | Leave on. tehas uses installation tokens, which always last one hour |
| Request user authorization (OAuth) during installation | Off |
| Enable Device Flow | Off |
| Webhook, Active | Off. tehas polls; it needs no public address |
| Where can this GitHub App be installed? | Only on this account |

**Repository permissions**, everything else "No access":

| Permission | Access | What tehas does with it |
| --- | --- | --- |
| Contents | Read and write | Push cycle branches, read the code and releases |
| Issues | Read and write | Labels, comments, issue edits, closing |
| Pull requests | Read and write | Open, edit and ready pull requests |
| Metadata | Read-only | Required by GitHub |
| Actions | Read-only | Read CI runs |
| Checks | Read-only | Read a pull request's checks |
| Commit statuses | Read-only | Read a pull request's statuses |

Leave **Workflows** at "No access" on purpose: with it off, no cycle can push a
change to `.github/workflows/`. No organisation or account permissions, and
subscribe to no events.

Create the app. On its **General** page note the **App ID**, and under
**Private keys** generate one: a `.pem` file downloads. Keep it secret; it is
the app's only credential. Install the app (**Install App**, then **Install**
next to the organisation) on the product repository.

Then give the app to the host with `tehas setup --app-id <App ID>
--app-key-file <key>`, or by hand as the tehas user:

```bash
install -m 600 <downloaded>.private-key.pem ~/.config/tehas/adapter-app.pem
```

and one line in the instance's `instance.env`:

```bash
TEHAS_ADAPTER_APP_ID=<App ID>
```

The key stays in `~/.config/tehas`, outside the instance directory, and is
never given to a cycle's container. The installation ID and the bot's login
are not written down: the first command that needs them asks the code host with the
app's key and keeps the answers in `~/tehas/state/github/installation` and
`~/tehas/state/github/login`. If the app is not installed on `TEHAS_REPO`,
every command says which repository and gives the install link.

Commits a cycle makes are authored as the tehas user's git identity. `tehas
setup` sets it to the app. By hand, the bot's user ID is
`gh api 'users/<slug>[bot]' --jq .id`:

```bash
git config --global user.name '<slug>[bot]'
git config --global user.email '<user id>+<slug>[bot]@users.noreply.github.com'
```

Then check it:

```bash
. ~/tehas/env.sh
tehas adapter check
```

It prints the app, the installation, the bot's login, when the token runs out
and whether the installation reaches `TEHAS_REPO`, and never the token itself.
tehas installs no `gh`, and a `gh` a person runs acts with their own login. The one an older `bootstrap.sh` put in `~/tehas/bin` stays, first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls: run a `gh` of your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2
([bootstrap.sh](/bootstrap)).

## The permission to read the checks

With `TEHAS_BRANCH_CHECK` set, each poll reads that check on the branch's
head commit: its check runs, the commit's statuses and the workflow runs of
GitHub Actions that the check runs belong to, in one GraphQL question. The
adapter needs these repository permissions on the app for it:

| Permission | Access | What the poll reads with it |
| --- | --- | --- |
| Actions | Read-only | The workflow runs of the commit |
| Checks | Read-only | The check runs of the commit |
| Commit statuses | Read-only or more | The commit's statuses |

When the adapter refuses the read, the poll says so once each poll:

```text
WARN: the code host refused to say the checks of main; the factory's account may lack a permission (host/docs/adapter-app.md#the-permission-to-read-the-checks)
```

The check is then unreadable, never passed: the poll also says `the check
<name> on main could not be read: cycles start`. Where the branch's commit was
red when last read, it goes on holding instead, and says `red when last read,
at <time>; not readable since`
([Limits that hold work back](/operating#limits-that-hold-work-back)).

To add the permission to an app made before:

1. On GitHub, open the app's settings: **Settings**, **Developer settings**,
   **GitHub Apps**, then **Edit** next to the app.
2. Under **Permissions and events**, **Repository permissions**, set
   **Actions** to "Read-only" (and **Checks**, if it is not), then **Save
   changes**.
3. The owner of the installation accepts the new permission: GitHub asks
   them by mail, or on the account's **Settings**, **GitHub Apps**,
   **Configure** next to the app, **Review request**, then **Accept new
   permissions**. Until they accept, the installation keeps the old ones.

The next poll's token carries it; nothing on the host changes. An app made
with `tehas setup --new-app` asks for all three.

## Moving a host that used a token

`GH_TOKEN` in `~/.config/tehas/env`, `GH_CYCLE_TOKEN` and `TEHAS_CYCLE_LOGIN`
are refused: any command stops with exit 78 and says
`<NAME> is no longer used: the factory acts as the adapter's app.` Take them out,
make or give the app as above, and run any command again.
`TEHAS_GITHUB_APP_INSTALLATION`, `TEHAS_BOT_LOGIN` and
`TEHAS_MILLWRIGHT_LOGIN` are not settings, except `TEHAS_BOT_LOGIN` with an
upstream named: then it is the bot's login, a line the factory's manager
writes and the load reads in place of `state/github/login`
([adapter-upstream](/contract#adapter-upstream)). Without an upstream named
the installation is looked up and both logins are the one in
`~/tehas/state/github/login`, unless `TEHAS_MILLWRIGHT_APP` names a second
app as the millwright. Since tehas 1.0 a line that sets one with no upstream
named stops every command with exit 78; take them out too.
`tehas setup --token-file` and `--app-installation` are unknown options (exit 64).

## What tehas does with it

- `tehasbot adapter-token` asks the adapter host for a new token, on the
  cycle's socket, and keeps it in `~/tehas/state/github/token` (mode 600)
  until fewer than 10 minutes are left. The host asks the code host, and the
  command signs the short JSON Web Token with the key for that one call
  alone. The answer must be for the scope and the repository asked, with
  its end ahead, and for the project's id on record; otherwise the token
  is dropped and nothing is kept. The app mints the token in this
  process, as in 2.1, with the project's id held, in two cases alone. In
  the first no adapter host takes the call: no socket directory is set,
  the release's list of hosts cannot be read, or nothing listens on the
  cycle's socket. In the second the host answers that it does not serve
  the credential port at all, as a host older than the port does. Two
  roads lead here: a host updated from 2.1 before its adapter host is set
  up, which in 2.2 keeps it, and a first `tehas setup`, which always runs
  before root's `bootstrap.sh plugins` step. Either way one line on
  standard error says why, and for what the app mints in this process:
  always for the one repository asked, and for the host's own token with every
  permission the app holds. While a host token minted that way is kept, each
  command that is handed it asks the adapter host once first, where a
  socket directory is set: when the host answers, its token replaces the
  kept one and nothing more is said of it. Where no host takes the call,
  the kept token is handed out and the command says so on standard
  error, until a new token replaces it. A host that takes the call and
  fails ends the command as below, and the kept token stays. A socket that
  stands but does not take the call, such as one this user may not open,
  ends the command with exit 1 and the socket's own words. A host that
  took the call and failed ends the command with exit 1 and the host's
  line, nothing kept and nothing minted in this process: a plugin it
  could not start, the code host it could not reach, or any refusal of its own.
  An app without Contents, Issues or Pull requests write is told so by
  name, after a refusal of the host. Each mint holds the
  project's id against the id on record in the state store: an answer that
  names the token's repository is held by that id; the answer to an ask with
  its permissions that names none is refused and kept by no hand; and the
  host's own ask, which names no permission, then reads the repository's id
  with the
  new token itself before anything is kept, only where a record stands. A
  token answered for another project is dropped with exit 78 and the
  project-made-again words, and nothing is kept; with nothing on record a
  mint is held by no refusal.
- `env.sh` gives git's github.com credential helper, `tehasbot
  git-credential`, which asks for the token at every call, so a command that
  runs for hours never holds an expired one, and runs no `gh`. The
  dispatcher's poll is the one caller that asks once: it takes the token at
  its start and gives it to `tidy`, `status` and `health` as
  `TEHAS_GH_TOKEN` when the poll runs them, so none of them asks again (#938,
  #965).
  The poll keeps it in memory only - never in a log, a file, or the
  poll's record.
- A cycle's container is never given the app's own token. It gets a second
  token from the same app, narrowed to the product repository with Contents
  and Pull requests write and Issues read (#1814): `tehasbot adapter-token --cycle`
  makes it and keeps it in `~/tehas/state/adapter-cycle`, beside the name git
  sends with it. The container is given that directory read-only, at
  `/run/tehas/adapter`, and no token as a variable:
  its git asks the installed helper of the image, which answers from those two
  files alone. The
  cycle's pull request and comments carry the app's `<slug>[bot]` login, so no
  user account is behind a cycle and none can be suspended. Without the
  narrowed token no cycle starts. A planning turn's and a manual session's container is given a token
  of the same body, made when the command starts, minted through the
  upstream when one is named, renewed every 5 minutes
  while the container runs (`tehasbot adapter-token --session`) and kept in
  `~/tehas/state/adapter-session`, read-only, never the key or the app's own
  token, and the plugin's `gh`, where the container has it, reads the token
  there at every call.
  Neither token can label an issue or comment on one: the issue writes of a
  container are not made with it. A cycle's `gh issue create`, `gh issue edit`
  and `gh issue comment` go to the host instead: through forge.sock, told
  below, where `gh` is [tehas-forge](/tools-adapter#tehas-forge), and where it is
  the plugin's through the cycle's relay
  directory (`<workspace>.state/relay`, `/run/tehas/relay` in the container):
  `tehas work` runs them with the app's token, asked for each one, and only
  with a title, a body and an issue number. A comment goes only on the
  cycle's own issue or on one the cycle created through the relay, and an
  edit only on an issue the cycle created during that cycle. A cycle has at
  most 50 such writes. A label, an assignee, a milestone, a project, a
  state, another repository, a body over 1 MiB, a link in place of a file,
  a title or body with `<!-- tehas:` in it, in any letter case and with
  any white space after `<!--`, and a title or body that reads as the
  factory's used-approval mark are refused with the reason. A cycle's
  container may also write them through forge.sock, the socket of the
  cycle's supervisor (`<workspace>.state/forge`, `/run/tehas/forge` in the
  container, read-only, with no token in it): the supervisor holds the app's
  token in its own memory for the cycle's life and lends it to each issue
  write, or, behind an upstream, holds none and sends the call's scope word
  instead, and the two roads share one count of 50,
  a pull request's writes through forge.sock among them, and one set of the
  issues the cycle created. A planning turn and a session have no relay. They
  have a forge.sock of their own, served by `tehas plan` and `tehas dev` while
  the container runs, as the session, with the token of
  `tehasbot adapter-token --lend`, which no container is given (behind an
  upstream, a scope word in its place), and its
  writes held to no rule of the relay's; that of a session on a person's
  token is served as the person, with the person's own token on either path
  ([its known limits](/contract#amended-for-23)). `tehas work` renews the cycle's token
  every 5 minutes while the cycle runs. A failed renewal is one line
  in the cycle's work log, never a token, and is tried again after 30 seconds,
  so two failures in a row no longer let the token run out. One renewal
  that runs past 60 seconds is stopped, with what it started, and counts as a
  failed one, so a hung call to the adapter neither stops the renewals nor holds
  the end of the cycle. The renewer is
  `tehas-cycle renew` (`console/cycle/src/renew.rs`). It ends within a second
  of a `tehas work` that was killed outright, so it does not keep the issue's
  lock after its cycle is gone.
- The dispatcher and the refresh take the bot's login from
  `~/tehas/state/github/login`, because an installation token cannot ask
  github.com who it is. The millwright is that same login unless
  `TEHAS_MILLWRIGHT_APP` names a second app, and only a second app's labels
  can start an epic's parts (see [the millwright](/operating#the-millwright)).
- When a new token finds the app renamed or changed for another one (see
  [the commands page](/tools-adapter)), github.com is asked for the user id of
  the new login, which is recorded in `~/tehas/state/account-ids` before
  `~/tehas/state/github/login` is rewritten; the old pair stays.
  `~/tehas/state/github/login.app` says which app the login was kept for, and
  at which address; while it names none, the id is asked at each new token. A
  recorded id that differs stays, no app is kept for it, and each new token
  says so again and names `tehas update --accept-id`. Look at the account on
  GitHub before you accept an id: a name that was given up can be taken by
  somebody else. When the bot has no pair of its own and its bare
  name holds another id, nothing is recorded either: the line names both ids
  and `console ids record`, which asks a person
  ([accounts by user id](/tools-update#accounts-by-user-id)). A bare name the
  settings list as an account of that id holds nothing back. If the id cannot
  be read or written, the kept login stays and the next token tries again. The
  dispatcher knows the bot's comments by that user id, and by login only when
  none is recorded, so a question asked before the rename is still found.

No program of the factory starts `gh`, and neither `install.sh` nor
`bootstrap.sh` puts one on the host. What the dispatcher writes goes through
the adapter host, and each poll counts its own writes for the `poll` line of `tehas status`
([What a poll costs](/operating#what-a-poll-costs)). A
`~/tehas/state/adapter-writes.log` on a host is an older tehas's: nothing writes
it or reads it any more, and the upkeep of the state directory still rotates it.

[The commands page](/tools-adapter#tehasbot-adapter-token) has the details.

## Which tokens are narrowed, and which are not

Three shapes of token come from the same app.

The container's token, the one a cycle's, a planning turn's and a
session's container is given, is narrowed at the mint: the ask names the
product repository and the cycle's own permissions and nothing else, so
the adapter hands out a token that cannot write more than the container is
meant to. The adapter refuses a mint that names a permission the installation
does not hold, so a container needs the app to hold that table before it
starts.

The token the supervisor behind forge.sock lends its own calls for a
container is narrowed the same way: the container's permissions with
Actions, Checks and Statuses read beside them, held on the host alone
([tehasbot adapter-token](/tools-adapter#tehasbot-adapter-token)).

The host's own token, the one the host's git, the dispatcher, the cycle
supervisor and the console act with and `tehas setup` checks, is made
in one of two ways, by who takes the call of `tehasbot adapter-token`.

Without an upstream, when the adapter host takes it, the host asks
the code host with the mint row of the adapter plugin. The ask names the repository of `TEHAS_REPO` alone,
so the token reaches no other repository the app is installed on. It
asks for the permissions of the plugin's `full` row: Contents, Issues and
Pull requests write, and Actions, Checks, Metadata and Statuses read. Each
is asked at no more than the installation was granted, and a permission
the installation was not granted is left out, so an app made with fewer
read permissions still gets a token. But when the installation lacks
Contents, Issues or Pull requests write, the host does not send the mint
and refuses it. The token command then stops with exit 1 and keeps
nothing, and the app does not mint in this process instead.

When no adapter host takes the call, as
[What tehas does with it](#what-tehas-does-with-it) says, on a host
updated from 2.1 before its adapter host is set up or at a first
`tehas setup` before root's `bootstrap.sh plugins` step, the app mints
the token in this process, as in 2.1, and the host's own token names the
repository of `TEHAS_REPO` at the mint and no permission: the code host gives
it the permissions the installation holds, on that repository alone. The bound
of its permissions is the app itself: the manifest of
`tehas setup --new-app` and the owner's acceptance of it, never a list
pinned at the mint. A host token can still never reach more than the app
holds, because the installation's own permissions are what answer an ask that
names none.

## What a container's token may do

A cycle's, a planning turn's and a session's container get the narrowed
token, never the app's own. It has these permissions on the product
repository and on nothing else:

| Permission    | Access |
| ------------- | ------ |
| Contents      | write  |
| Pull requests | write  |
| Issues        | read   |
| Metadata      | read   |

github.com lets a token with Pull requests write manage the repository's labels:
create, rename and delete them. Its tables list Issues write or Pull
requests write for those calls. So a container can rename a label, though it
cannot apply one to an issue or comment on one with this token. The
dispatcher does not take a label's name as proof of what it is: it pins each
granting label, as the next section says. The host token, the app's own, is
not narrowed to a table like these container tokens. It reaches the product
repository alone, whoever mints it. A 2.1 or 2.2 host's own token reaches
every repository the app is installed on where no adapter host makes it, and
one kept from such a host does so after its update until it ends, an hour at
most. So install the app only where the factory works. A plugin in a private repository
is an exception, with [what it
costs](/plugins#a-plugin-in-a-private-repository).

## Label pins

The dispatcher keeps the node id of each label whose application
grants work (`tehas:ready`, `tehas:plan`, `tehas:refine`, `tehas:finish`,
`tehas:blocked`, `tehas:lean` and `tehas:classic`) in `~/tehas/state/labels`,
one `<name><tab><id>` line each. The queue read of each poll asks the
tickets for the repository's `tehas:` labels with their ids, and the label
events read from the adapter carry the id of their label:

- Whatever makes the labels pins them; the poll never does. `tehas setup`
  makes the labels on the adapter's host and pins them. `tehas labels`,
  which `install.sh` runs and `tehas update` runs when the table of labels
  changes, makes the labels and then pins them, and prints
  `pinned the label <name> as <id>`. With an upstream named the industry
  makes the labels and then runs `tehas labels` on the host: there it makes
  no label, names each one missing, and pins the granting labels it finds.
  Every road pins the same way. With no file yet it pins every granting
  label it finds, so a host that ran it at install has a pin for each. Once
  the file exists it pins only a label it made itself, one that did not exist
  before it ran: a label that was already there with no pin could be another
  label renamed to the name, so it is named (`not pinned: ... was there before
  with no pin`) and the command exits 1. The one exception is a label the adapter
  says was created within a minute of a label that is pinned and still that
  label: the same `tehas labels` run made both, so it is pinned (`pinned the
  label <name> as <id> in state/labels: it was made with the pinned labels`).
  A renamed label keeps its creation time, so this does not take one. This is
  how `tehas:blocked`, pinned from 1.0, gets its pin on a host from before.
- With an upstream named the industry runs `tehas labels` again after each
  step that makes a label, so a label it makes later, one that was missing
  when the pins were made, gets its pin there: a granting label with no pin
  that the adapter says was created within a minute of the run is pinned as
  one the run made (`pinned the label <name> as <id> in state/labels`). A
  label made earlier with no pin is still named and refused, and a person
  adds its line by hand.
- The poll never pins and never writes the file. A host with no file, a
  fresh one or one from before the pins, has no granting label that counts,
  and each poll logs `WARN: no label pins in state/labels: run tehas labels`,
  whatever room it has, until `tehas labels` pins them.
- A granting label with no line in the file grants nothing: its applications
  count as nobody's and the poll logs `refused: the label <name> (<id>) has no
  pin`. A label that was missing when the pins were made therefore cannot be
  brought in by renaming another label to its name.
- An application whose label id is not the pinned one counts as nobody's:
  it starts nothing, and the label is taken off as one applied by an
  account that is not allowed. The poll logs `refused: ...` with the label's
  name, the pinned id and the event's id. When the label that now carries a
  granting name is not the pinned one, no application of it counts that poll,
  and the log says `refused: the label <name> is not the one pinned`.
- The log names such an application's account `unknown`. It is no account:
  it counts as nobody's even when `TEHAS_ALLOWED_LABELERS` names an
  account called `unknown`, whose own application of a pinned label counts
  as any listed account's does. The same holds for a millwright app called
  `unknown`.
- A pinned label the poll's read of the labels did not name (deleted, or
  pushed off the read's page of 100 by other `tehas:` labels), and every
  pinned label when the labels could not be read, grants nothing that poll:
  label events read from REST carry no label id, so they could not be told
  from another label renamed to the name.
- A file that is there and cannot be read refuses every granting label:
  a symbolic link, something other than a regular file, a file tehas may not
  read, one over 64 KiB, or one with a line that is not `<name><tab><id>` or
  a name on two lines. Each poll then logs one line, `WARN: the label pins in
  state/labels cannot be read (<why>)`, no application of a granting label
  counts, and the poll writes nothing to the file. `tehas labels` stops with
  exit 78 and the same line, before it asks the adapter anything, and leaves the
  file as it is. Only a file that is not there at all is pinned whole by
  `tehas labels`. Blank lines, CRLF line ends and spaces or tabs after an id are
  read past: the pins count as written, the poll leaves the file as it is,
  and the next `tehas labels` writes it plain.
- A refused `tehas:blocked` starts nothing, but it still holds: an issue
  that carries it waits as it would for an allowed account's, on the marked
  comment or on the label alone. A refused pin never lets an issue start
  sooner.

A label renamed into a granting name, for example a person's `bug` renamed to
`tehas:ready`, therefore grants nothing: its old applications carry the id of
the old label.

To delete and recreate a `tehas:` label, remove its line from
`~/tehas/state/labels` and delete the label, then run `tehas labels`: it makes
the label and pins it. With an upstream named `tehas labels` makes no label:
have the industry make it again, and the `tehas labels` its step runs after it
pins the label, as one made within a minute of the run. Run later than that,
`tehas labels` names the label as there before with no pin and exits 1; add
its line by hand as below. To pin a label that is there and has no pin, after
checking on the code host that it is the label it should be, add its line
(`<name><tab><id>`, the id `tehas labels` printed) to the file by hand.
`tehas labels` never changes a pin that is there. Until a label is pinned its
applications count for nothing.

To repair a file that cannot be read, make `~/tehas/state/labels` a regular
file owned by and readable by the tehas user, of `<name><tab><id>` lines, one
per label. If it cannot be repaired, check on the code host that each granting
`tehas:` label is the one it should be, remove the file and run
`tehas labels`: with no file it pins every granting label it finds.

## The relay is a security channel

The relay and forge.sock are the two ways a cycle's container reaches the code
host's issues with more than read access, and one set of rules holds both. The
plugin's `gh` and `tehas-ask` take the relay, tehas-forge takes forge.sock. The
relay is a host channel and is held to the rule that
nothing may widen what a container is given (the mounts and variables of
`tehas work` are pinned by `console/cycle/tests/work_container.rs`). The container gets a
directory to leave requests in. It gets no token for it and no way to ask for
anything but the three commands. The host reads each request, checks it and
makes the write itself through the adapter, with no word of the
request given to gh as an argument. It refuses, with the reason written back
to the cycle:

- a command other than `gh issue create`, `gh issue edit` and `gh issue comment`;
- a label, an assignee, a milestone, a project, a state change and another
  repository;
- a comment on an issue other than the cycle's own and the ones it created;
- an edit of an issue the cycle did not create during that cycle;
- a body over 1 MiB, a link in place of a file, and any text containing
  `<!-- tehas:`, in any letter case and with any white space after `<!--`;
- a title or body that reads as the factory's used-approval mark: only the
  factory posts that mark, when a start has taken an approval comment;
- a create without a title and a body, a comment without a body or with a
  title, and an edit with neither;
- a second create of a title while an earlier create of it has an end that
  is not known: the agent is told to look through the open issues for the
  title first;
- the 51st write of a cycle.

Before an edit the host reads the issue twice, and it edits only if the
title and body are the same in both reads. If another account changed them
in between, the cycle's `gh` fails with one line that says so, and the agent
reads the issue again. The adapter cannot make the write itself conditional, so
this covers the moment of the edit only, not an edit made before it.

The container waits 120 seconds for the answer, and the host ends its calls to
the adapter 110 seconds after the request was left. A request that waited so long
behind others that under 60 of them are left is refused, and nothing was
written. When the end of a write is not known, the answer says so and asks the
agent to read the issue before it writes again.

A write that is made answers the cycle's `gh` with its link, as gh prints
one. A write the adapter refuses or that cannot reach it answers with one line in
tehas's words, never the adapter's own error text.

A title and a body that pass are each masked as one whole text before they are
posted: tokens, keys, passwords, private addresses and the host's names are
taken out, within [the limits of the mask](/host#what-the-mask-reads). A value
of several lines is found whatever line ends the text has. Every `@` mention
gets a zero-width space after the `@`, so a cycle's text notifies nobody.

The host also takes the marker apart where it quotes an agent's text itself, in
its own comments and in the plan, so a marker an agent wrote cannot come back
as the factory's.

## Things seen on the first app

- A token's answer for a repository says `"push": false`. That field is a
  user's access and is not filled for an app; Contents write is what lets it
  push.
- github.com names the app `<slug>[bot]` in REST answers and `<slug>` in GraphQL
  and `gh --json`. tehas drops the `[bot]` where it compares the two.
- Moving an existing factory from a machine user to an app: comments the old
  account wrote stay where they are, but if that account is suspended they are
  hidden, and the dispatcher cannot see a question it asked there
  (`skip #N: its question is not among the last 100 comments; tehas:question
  is set and no comment carries the question, so the issue waits until its
  open points are answered or the label is taken off`). Take `tehas:question`
  off and apply `tehas:ready` or `tehas:refine` again to go on with such an
  issue. A
  question on record that is there but was written by another account than
  the bot is said as `skip #N: its question was written by 'X', not the bot
  'Y'`.
