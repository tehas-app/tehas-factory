---
title: tehas setup, labels, check-product and init-product
description: "Writing this host's instance and starting the factory, and the checks of the product's contract."
---

# tehas setup, labels, check-product and init-product

## tehas setup

```
tehas setup --repo tehas-app/tehas-factory --labelers janit --new-app \
  --endpoint http://gb1:8086/v1
```

The first setup of an instance, as the tehas user, after
[bootstrap.sh](/tools-releases#bootstrapsh). Before the first install `tehas` is not on `PATH`
yet: run it from the tree it came in, `~/tehas/current/bin/tehas setup` for a
release or `~/tehas/platform/bin/tehas setup` for a checkout. What it is not
given it asks for when there is a terminal; without one, a missing setting is
exit 78. A setting it takes from an `instance.env` that is already there is
read, not run: one that holds a `$` or a backtick outside single quotes is
exit 78, since the shell that sources the file would read it otherwise. The
app's ID and the path of its key are taken as the factory takes them, from a
shell that runs the file, so a path may start with `~/` and a comment may stand
behind it. A `$` in one of those two is exit 78 too, but not in an old line of
2.1 beside a new one, which is not used.

| Option | What it is |
| --- | --- |
| `--repo <owner/name>` | The product repository |
| `--labelers "<a> <b>"` | The logins whose labels count, written to `TEHAS_ALLOWED_LABELERS`. Never the bot |
| `--new-app` | Make [the adapter's app](/adapter-app) the factory acts as (below) |
| `--app-owner <login>` | The organisation or user that owns the new app. Without it, the repository's owner |
| `--app-name <name>` | The new app's name, up to 34 characters. Without it, `<repository>-factory` |
| `--app-id <id>`, `--app-key-file <file>` | An app you have, in place of `--new-app`: its ID and its private key, a regular file (a pipe is refused with 78). Both or neither, and not with `--new-app`, else exit 64 |
| `--app-client-id <id>`, `--app-secret-file <file>` | For an app made before: its client id and a client secret made on its settings page, for the plugins' sign-in ([A GitHub App](/adapter-app#the-client-for-the-plugins-sign-in)). The secret is the file's first line, `-` for standard input. Each is one word of printable characters, else exit 78. A client id that is the secret or in the form of one, or that is of another app than `TEHAS_ADAPTER_APP_ID` names, is exit 78 too, also with `--force`, and so is a client secret that has the form of a client id; where the app cannot be told, as with an upstream named, a line says so. That the secret is the app's is not checked. They are written to `~/.config/tehas/adapter-app.client-id` and `adapter-app.client-secret`, mode 600, once every check passed. A value there that differs is replaced only with `--force`; a client id in another letter case is no difference. Both or neither, and not with `--new-app` or the answer `new`, else exit 64 |
| `--endpoint <url>` | The OpenAI-compatible model endpoint, with its `/v1`. Its models are read from `<url>/models` |
| `--model <id>` | The model. Needed when the endpoint offers more than one and there is no terminal to pick on |
| `--model-key-file <file>` or `-` | The endpoint's key, if it takes one. It goes in `~/.config/tehas/env` as `TEHAS_MODEL_KEY_<PROVIDER>`, and `models.json` names that variable. Curl gets it on standard input. Without the option, setup reads the key already in that file; a key there that holds a `$` or a backtick outside single quotes is refused with a line that names the key and not its value, since setup reads the file and does not run it |
| `--provider <name>` | The provider's name in `models.json`. Without it, `main` |
| `--upstream <url>` | The upstream the adapter host speaks to: `https://<host>` or `https://<host>:<port>` (a lower case host name, no IP address, an optional port), or `direct` for none. Written to `TEHAS_ADAPTER_UPSTREAM` in `instance.env`, held to the setting's rule: a value out of form exits 78. With an address, `--upstream-spki`, `--upstream-cert` and `--upstream-cert-key` go with it; `--upstream direct` takes none of them and takes out of `instance.env` the three companion lines an earlier upstream run left, saying each one as it goes; one of the three without `--upstream`, or an option given twice, exits 64. With an address and its three companions, setup skips the step of the adapter's app: it asks no App question, makes no App, writes no `TEHAS_ADAPTER_APP_ID` line, and says in one line that `--new-app`, `--app-id` and `--app-key-file` are not used. With `direct` or no upstream the App step is as before. The path through an adapter upstream is still being built, does no work in this release, and a factory that has to work names no upstream |
| `--upstream-spki "<pin>[ <pin>]"` | One or two different sha256 pins of the upstream's server key, 64 lower case hex characters each, separated by one space. Written to `TEHAS_ADAPTER_UPSTREAM_SPKI` double quoted, held to the setting's rule |
| `--upstream-cert <path>` | The absolute path of the client certificate the adapter host presents to the upstream. Written to `TEHAS_ADAPTER_UPSTREAM_CERT`. The path is checked by the setting's rule and the file is never opened: root owns it and setup runs as the person |
| `--upstream-cert-key <path>` | The absolute path of that certificate's key. Written to `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, checked as a path and never opened like the certificate |
| `--control-issue <n>` | Ignored: setup makes no control issue. `<n>` is still read as a number: one that is not exits 78, a missing value exits 64. The flag goes in 3.0 |
| `--no-build` | Leave out the sandbox image and the product's gates |
| `--force` | Replace a setting that is there and differs |

`--labellers`, `--token-file` and `--app-installation` are unknown options:
each exits 64 and says why. `--labellers` is now `--labelers`; the factory
acts as the adapter's app, so there is no token file; the app's installation on
the repository is looked up. Run again on an instance that
names an app and has its key, setup checks that app; `--new-app` then makes
none. It reads the key from the file `TEHAS_ADAPTER_APP_KEY` names, where the
instance has that line. An app a host of 2.1 names under `TEHAS_GITHUB_APP_ID`,
with its key in `github-app.pem` or under `TEHAS_GITHUB_APP_KEY`, is found the
same way, each old name with its notice; setup renames none of them. Where an
old and a new name are both set and differ, the new one is used, and setup says
so. A key in `~/.config/tehas/adapter-app.pem` with no
`TEHAS_ADAPTER_APP_ID`, or an app ID with no key, stops `--new-app` with 78 and
names `--app-id` and `--app-key-file`.

To change the model endpoint, its key or the model of a running factory, drain
it first with `tehas drain --wait <seconds>`: a cycle that is being prepared
while the settings change ends with 78, and its issue is parked until a person
asks for a retry. Then run `tehas setup --force` with the new `--endpoint`,
`--model-key-file` or `--model`, and `tehas limit clear` once it says done.
A cycle or session that already runs keeps the old endpoint and key to its end.
Setup runs `install.sh`, which puts the change in use: the one beside
the command, else that of `~/tehas/current`, or of the platform checkout on a
host that updates from git. Where it finds none it says so, changes nothing and
exits 78. Where `install.sh` fails, setup fails too: the settings are written and
not in force yet, and the line names the command that puts them in force. Where
the shell's `TEHAS_INSTANCE_DIR` names another folder than the factory's units
read, setup changes nothing, names both and exits 78. On a factory that an
industry runs it says that the industry writes
its own gateway back at its next upgrade: change it in the industry's settings
too.

With an upstream given, or kept in an `instance.env` of an earlier run,
setup prints the commands that take the four onto the adapter host's
unit after its steps, as the last thing the run says, in the words
`install.sh` has for its later line (see
[Root runs its own copy](/bootstrap#root-runs-its-own-copy)). The last
command ends `plugins <user> --repo <owner/name>
--upstream <url> --upstream-spki "<pins>" --upstream-cert <path>
--upstream-cert-key <path>`, and with `--upstream direct` alone for none
([bootstrap.sh](/tools-releases#bootstrapsh)). A differing upstream line in
`instance.env` is replaced only with `--force`, as for every other setting.

With an upstream named this step is skipped: `--new-app`, `--app-id` and
`--app-key-file` are not acted on, no key is installed and no app is made,
and the run says the options are not used. The bot's login is then the
`TEHAS_BOT_LOGIN` line the factory's manager writes in `instance.env`
([adapter-upstream](/contract#adapter-upstream)). With `--new-app` on the app path,
after the endpoint check:

- It asks the adapter whether the owner is an organisation (`GET /users/<owner>`)
  and builds the app's manifest: Contents, Issues and Pull requests write;
  Metadata, Actions, Checks and Commit statuses read; no workflows, no events,
  the webhook off; private.
- It prints one `data:text/html` link. Pasted into a browser's address bar, the
  page posts the manifest to GitHub's new-app form for the owner. The same page
  is written to `~/.config/tehas/new-app.html`, mode 600, for a browser that
  will not open the link: the file is on the host, so copy it to the machine
  the browser runs on. A link in place of the file or its directory is not
  written through.
- GitHub shows the permissions. Create the app, and GitHub opens the owner's
  page with `?code=...&state=...`. Paste that address, or the code alone, at
  setup's prompt. An address must carry the state this run made (random, 48
  hex digits); one with another state or none is refused with 78.
- It hands the code to the adapter host's credential port, and the component
  sends it to `POST /app-manifests/<code>/conversions` (no authentication).
  A code lasts an hour and works once. The wait for the installation after
  the making asks the adapter host's credential port too. The answer's key is written to
  `~/.config/tehas/adapter-app.pem` (a new file, mode 600) and the app's ID to
  `instance.env` as `TEHAS_ADAPTER_APP_ID` in the same step, and the page is
  removed. The answer's client id and client secret go to
  `~/.config/tehas/adapter-app.client-id` and `adapter-app.client-secret`,
  mode 600, for the plugins' sign-in; an answer without them, or a write that
  fails, is said and does not stop setup. The key and the app's secrets are
  never printed.
- With `TEHAS_DOMAIN` in `instance.env`, the manifest names the callback URL
  of the plugins' sign-in, `https://plugins.<domain>/_auth/callback`
  (`plugins-<sub>.<domain>` with `TEHAS_EDGE_ONE_LEVEL=on`). Without a
  domain it names none.
- It prints the install link `https://github.com/apps/<slug>/installations/new`
  and waits up to 10 minutes, asking the adapter host's credential port
  where the app is installed every 20 seconds, the new key signing each ask,
  for the app to be installed. Then the run goes on as with `--app-id`. A
  used-up limit of GitHub ends the wait: setup names the time the limit ends.
  Install the app, and run `tehas setup` again after that time: it finds the
  app and checks it.

In order, stopping at the first step that fails:

1. It checks that the endpoint offers the model. It looks up the app's
   installation on the repository (`GET /repos/<repo>/installation`); where
   there is none it names the repository and the install link. It makes a
   token from the key and checks that the token's permissions have
   `contents`, `issues` and `pull_requests` at `write`. It reads the app's
   slug (`GET /app`) and the ID of its bot, `<slug>[bot]`
   (`GET /users/<slug>[bot]`). Where `instance.env` names a repository the
   releases come from (`TEHAS_RELEASE_REPO`), the run says that it has to be
   public, or private with the app installed on it, and goes on: the update
   reads releases without an account unless the app stands on that
   repository. A check that fails stops the run with 1 and nothing
   written, except the key and the ID `--new-app` wrote. The token is kept in
   no file.
2. It writes the instance directory (`~/.config/tehas`, or the one
   `~/.config/tehas/instance-dir` names): `instance.env` with the five required
   settings and `TEHAS_ADAPTER_APP_ID`, and `models.json` with the provider's `api`,
   `baseUrl`, `apiKey` and the model's `id`. The directory is mode 700, the
   files 600. A given key is installed, mode 600, at the file
   `TEHAS_ADAPTER_APP_KEY` names in `instance.env`, wherever that is, else at
   `~/.config/tehas/adapter-app.pem`, and `instance.env` gets
   `TEHAS_ADAPTER_APP_ID`. A home of 2.1 keeps its old lines and its
   `github-app.pem`, and the key and the ID go there. Another key or
   another app ID is replaced only with `--force`, which writes over the key
   in that file, also where another program reads it, and also drops the token
   kept for the old key, and for another app what was looked up for it. The
   app's login goes to `~/tehas/state/github/login`, so the first poll knows
   the bot. When the run changed the app's client secret or a model key, it says
   that the one before is valid until it is deleted, whether the new one is too
   short for [the mask](/host#what-the-mask-reads), and, with the MCP server on,
   the command that restarts it. It prints no value and restarts nothing for it.
   From here the factory's git acts as the app through `tehasbot
   git-credential`, which reads the app from these files
   ([the adapter's app](/adapter-app)). tehas installs no `gh`; the one an older `bootstrap.sh` put in `~/tehas/bin` stays first on `PATH`, at its old pin, and nothing of 2.2 calls it ([bootstrap.sh](/bootstrap)).
3. It gives git the bot's login and noreply address
   (`<id>+<slug>[bot]@users.noreply.github.com`, the ID the one step 1 read),
   unless git already has a name or an email, which it keeps. The factory's
   own git calls (the clone of step 4 and its fast-forward fetch) start from
   one host function: it asks the token command for the read row first and
   only then starts git, with the helper
   `~/tehas/sandbox/tehas-git-credential <origin>` on the
   call's own line and `TEHAS_CREDENTIAL_DIR` naming the directory the
   command just kept its answer in: `state/adapter-read` for the clone, the
   fetch and the read of origin, and `state/adapter-cycle` for the push;
   with an upstream named every ask is the bare one and rides the cycle's
   directory. A call the command cannot answer stops in its own line before
   anything is made, and no token stands on a command line. Nothing is
   written to git's files. The run's children keep the helper
   `tehasbot git-credential` as environment-level configuration from
   `lib/adapter-app.sh`, which outranks git's files. With an upstream named the run's git and gh
   children read no git config file and no netrc of the person's at all
   (`GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_NOSYSTEM=1`,
   `NETRC=/dev/null`, and their HOME is a directory of the run's own, empty,
   under the instance's state directory), so no file of the person's can
   answer for git or gh there either.
4. It clones the product to `~/tehas/repos/<name>` with the factory's own
   git, on the token the token command answers when asked for it, when
   there is no checkout. A checkout it finds, such as one `tehas state unpack` brought
   from another host, it fetches from origin and fast-forwards on the
   branch it is on, with `--no-build` too, so the gates run on origin's
   code. A checkout with local
   changes, commits of its own, a detached HEAD, or a fetch that fails or takes
   over 120 seconds is left as it is: the run names the path and the reason in
   a line `no fast-forward of the product checkout <path> (<why>); the checkout
   was left as it is`, and goes on with its status unchanged.
5. It runs `install.sh`, the one beside the command or else that of the tree
   the host runs, then
   [tehas labels](#tehas-labels). With an upstream named neither the run nor
   `install.sh` makes labels, and each says the skip: this release leaves
   the labels out, and industry create and upgrade make them.
6. Unless `--no-build`: it builds the sandbox image when there is none, when
   it is not on the commit `PI_RUKAS_FOLLOW` resolves to, when the instance's
   `sandbox.Dockerfile`, or a file it copies, is not the one the image was
   built from, or when `install.sh` left the `sandbox` step owed because the
   platform's recipe changed (`~/tehas/sandbox/build.sh`), and takes that
   step off the record. It then
   runs the product's gates in it with `tehas check-product --sandbox` where
   that command is installed. Where it is not, it says the gates were not run.
7. It writes the timer's drop-in for `TEHAS_POLL_SECS`, or removes it at the
   default, and enables `tehas-dispatch.timer` and `tehas-dispatch.path`,
   restarting the timer when the drop-in changed. It starts the docs
   server, runs `tehas adapter check` (one mint, the login, the reach
   of `TEHAS_REPO`, never the token). It then records the repository's
   id in the state store: the code host's list of the app's repositories
   answers the id of `TEHAS_REPO`, and the store keeps the first id it
   is given. The adapter's writes are held to that id before anything
   is sent: the writes of a site's ticket, blueprint and code host
   handles, the remote the code host gives for a push, the console's
   ticket writes, and the writes and the push remote a program makes
   through the adapter host. So a name that has moved to another
   repository writes nothing, and a write whose check the adapter cannot
   answer is refused too; every write of a pinned site is refused while
   the state store cannot say what the id on record is, and the run
   says why on standard error. An id not on record pins nothing. The
   tidy's own label edits are not held to the id yet. An answer whose
   id differs from the one on record stops the run with 1 and names
   both ids, or says its own read failed where that read failed: the
   project was made again under its name, or the name moved. On the
   upstream path the id comes through a token minted through the
   upstream, not from the app; when no adapter host answers yet, the run
   says so in one line and leaves the pin and the ids of the accounts to
   the first `tehas update`, which records the pin and then the ids
   through the mint. An update that gets no token minted moves nothing
   and stops with 78, its line saying whether no adapter host answers or
   the mint was refused, and what to do. It prints
   the dashboard's address.

A second run changes nothing that is right: a value that is there is kept, no
second app is made and an image that is
there is not rebuilt unless its recipe changed, and the id already on record
stands. A
setting that is there and differs is never replaced without `--force`. The run
names each one and stops with 78 before it calls the adapter or the endpoint and
before it writes anything.

An instance set up before the id was recorded has none until its next
`tehas setup`: its writes go by unpinned until an operator runs setup
again. Run setup again to put the id on record.

The whole run is the console's (`console setup run`), and what steps 1 and 2
say goes to standard error. It writes `models.json` with its keys sorted. A
release carries the console; from a checkout that has not built one, setup
builds it with cargo first, in the few lines of bash that are left of
`libexec/setup`.

Exit 0 when done, 1 when a check or a step failed (78 when the step stopped
on its settings, such as 78 from `install.sh`), 64 on an unknown option or app
options that do not go together, 78 for a setting that is missing, malformed or differs,
a client id that is another app's, the client secret or in the form of one,
a client secret that has the form of a client id, a pasted address without the run's state, or when there is no
console and no checkout to build one from.

## tehas labels

```
tehas labels        # one line for the labels, one per label pinned
```

Creates the sixteen labels tehas uses in the product repository: `tehas:ready`,
`tehas:running`, `tehas:awaiting-merge`, `tehas:shipped`,
`needs-human-attention`, `tehas:question`, `tehas:plan`, `tehas:planning`,
`tehas:millwright-escalated`, `tehas:blocked`, `tehas:refreshing` (on a
pull request a [refresh](/operating#refreshes) works on),
`tehas:lean` and `tehas:classic` (see [choosing the driver](/operating#choosing-the-driver)),
`epic` (see [epics](/operating#3-what-happens-next)), `tehas:finish` (see
[finishing a stopped cycle](/operating#finishing-a-stopped-cycle)),
and `tehas:improvement` (a proposal the factory files).
`tehas:pause` is made no more: the control issue is gone, the label does
nothing from 2.0, and its name goes from the public surface in 3.0.
`tehas:refine`, `tehas:refined` and `tehas:replaced` are not made either, and
none is taken off an issue: see
[an issue that carries tehas:refine](/operating#an-issue-that-carries-tehasrefine).
Run it once for a new product, and again after pulling a version that adds a
label. Run again, it puts their colours and descriptions back. The labels are
the rows of `host/labels.tsv`, compiled into the console: the copy that
`install.sh` puts in `~/tehas/lib/labels.tsv` is not read. A change to that
file comes with a new console, and owes the `labels` step of the same update.
On a first install, a `tehas labels` that fails leaves the core units enabled
and only the `labels` step owed: `tehas update` makes the labels then.
It says `made the tehas labels`, or names the first label it could not make
and why, and a label that cannot be made stops none of the others. Its words
are not contract; its exit status is. It needs `TEHAS_REPO` and no other
setting. Exit 0 when every label is there, 1 when one could not be made, 64 on
any argument, 78 when the repository is not set, before any label is made. It
makes the labels through the adapter host, as every write of the factory goes:
where no site serves it, it says so and ends 78 with no label made.

## tehas check-product

```
tehas check-product             # one line per check
tehas check-product --sandbox   # and run the product's gates in the image
```

Checks the product checkout against the [contract](/new-project#what-the-product-repository-must-provide),
on the commit that cycles start from, the tip of `TEHAS_BRANCH` as the checkout
last fetched it, or of the default branch where that is not set, since a cycle
reads only what is committed there. One line per check, `ok` or `FAIL`:

| Check     | Passes when                                                                                     |
| --------- | ----------------------------------------------------------------------------------------------- |
| `origin`  | `TEHAS_WORK_REPO` is a clone of `TEHAS_REPO`                                                    |
| `default` | The branch that cycles start from is in the checkout: `TEHAS_BRANCH`, or the default branch, which `origin/HEAD` names |
| `agents`  | `AGENTS.md` is there                                                                            |
| `gate`    | `.pi/verify-cmd` has a line that is not empty or a comment. When there is a `.pi/work.json`, it is JSON of `version` 1, and its `verify.fast` and `verify.full`, the checks of a cycle, are texts: one line for each |
| `model`   | `.pi/settings.json`, when the product has one, names a model the instance's `models.json` lists. A `FAIL` only where the host's settings of Pi trust every project (`"defaultProjectTrust": "always"`): else no cycle reads that file, and the line is a `note` |
| `install` | One line per install a cycle runs before it starts: the first command of `.pi/install-cmd`, else one for each lockfile at the root or one directory down (see [the contract](/new-project#what-the-product-repository-must-provide)) |

Where `TEHAS_CYCLE_MERGE` is on and `.pi/work.json` of that commit says
`"autoMerge": true`, one line more, `note  merge`, says that a cycle may merge
into that branch. It is no check and changes neither the exit status nor the
result: whether the branch requires status checks is not looked at, and
[before a cycle may merge](/new-project#before-a-cycle-may-merge) says how to see it.

With `--sandbox` it then clones that commit into `~/tehas/tmp/<name>`, `<name>`
the repository's name, and works in the sandbox image as this user and in the
slice. It runs the installs at the root of the clone, then, in a worktree of the
clone as pi-rukas makes one in a cycle, `.pi/worktree-setup` with `sh` when there is one,
then `verify.fast` and `verify.full` of `.pi/work.json`, the commands a cycle runs, and last the
first command of `.pi/smoke-cmd` when there is one. When one of them fails or runs too long, the
`FAIL sandbox` line names it. Where `.pi/work.json` names neither, or is not there, the first command
of `.pi/verify-cmd-full` (else `.pi/verify-cmd`) runs in their place. A `.pi/work.json` that cannot be
read is a `FAIL gate` line and no gate runs, for lean stops every cycle on such a file. An install that fails, or a tool
the image lacks (`no pnpm in the sandbox image`), is a `FAIL install` line and
no gate runs. Both containers get the limits a cycle's container gets on this
host, made by the same code (see [Limits and concurrency](/host#limits-and-concurrency)):
the memory ceiling, the CPU quota, the floor, the pids limit and the weight. No
cpuset is set, so `nproc` inside counts the host's CPUs, as in a cycle. When
the slice cannot be used, the check prints the line `tehas work` would, such as
`tehas check-product: no slice file on this host (sudo ./bootstrap.sh slice)`,
exits 78 and clones and starts nothing. The gates' container may run for `TEHAS_VERIFY_TIMEOUT` seconds
(1800 by default, [as long as one run of a check may take](/operating#the-gates-bound-and-the-cycles-at-once) in a cycle without a setting). One still
running then is killed by its name and is a `FAIL sandbox` line, `the gates did
not end within <n>s` or, for a command of `.pi/work.json`, `verify.full of .pi/work.json did not end
within <n>s`, so a gate that hangs fails `tehas setup` instead of holding it. That time is for all the
gates together. A cycle gives each command 30 minutes, or `verify.tierMinutes` of `.pi/work.json`: for a product
whose checks take longer, raise `TEHAS_VERIFY_TIMEOUT` to as much. The clone and its worktree are removed afterwards; the product's
checkout gets no worktree and no branch.

It changes nothing in the product. The result goes to
`~/tehas/state/check-product.json`, which `tehas status` prints as its
`product` line and `./install.sh --check` as its `Product:` line; neither runs
the check itself, and the `Product:` line does not change install.sh's exit
status. Exit 0 when every check passed, 1 when the sandbox could not be run (no
image, or the clone failed), 3 when a check failed, 64 on a wrong argument, 78
when the settings are missing or malformed, no console stands beside the
command, or with `--sandbox` the slice cannot be used.
The command loads the settings; the checks and the run are the console's
(`console check-product`, `console/src/product.rs`).

## tehas init-product

```
tehas init-product             # a branch and a pull request with the missing files
tehas init-product --dry-run   # print the files, change nothing
```

Proposes the contract files the default branch does not have yet: `AGENTS.md`
(a short template), `.pi/verify-cmd` and `.pi/worktree-setup`. A file that is
there is never written. The gate and the install step are guessed from, in
this order: a `test`, `check` or `verify` target in the `Makefile`;
`package.json` (its `test`, `check` or `build` script, with npm, pnpm, yarn or
bun by the lockfile); `Cargo.toml`; `go.mod`; `pyproject.toml` (with uv when
there is a `uv.lock`); the `run:` steps of `.github/workflows` that mention
test, check, verify or lint. Each guessed file says in a comment that a person
should check it. With no guess, `.pi/verify-cmd` holds only a comment, and
`tehas check-product` still fails its gate check.

The work is done in a fresh clone under `~/tehas/tmp`. The files are committed
to the branch `tehas/init-product` and pushed by the factory's own git: the
push asks the token command for the cycle's row first and starts with the
helper
`~/tehas/sandbox/tehas-git-credential` on the line of the call, on the
token the command keeps in `~/tehas/state/adapter-cycle`, whose writes
cover contents and pull requests (the read token of a clone, a fetch or a
peek never rides it). The bot then opens the pull
request against the default branch. Where the adapter host is
installed and on, that open goes through the operator's code host port and no
`gh` runs for it. It
never commits to the default branch. Exit 0 when the pull request is open or
nothing is missing, 1 when git or gh failed, the open was refused, or
`tehas/init-product` is already on origin, 64 on a wrong argument, 78 when the
settings are missing or malformed, the checkout is not a clone of
`TEHAS_REPO`, no console stands beside the command, or the operator's adapter
cannot be reached. The command loads the settings and checks the checkout; the
rest is the console's (`console init-product`, `console/src/product.rs`).
