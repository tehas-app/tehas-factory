---
title: tehas update, install.sh and bootstrap.sh
description: "Bringing a host up to date, installing one, and preparing a fresh one."
---

# tehas update, install.sh and bootstrap.sh

## tehas update

Bring this host up to date in one command, from a release or from the platform
checkout.

```
tehas update                  # the newest release, or pull the checkout;
                              # install, run the follow-ups that apply
tehas update --to v0.8.1      # that release, an older one too
tehas update --to v1.0.0-alpha.1  # a prerelease, only ever when named
tehas update --check          # report what would change; change nothing
tehas update --pending        # run the follow-ups the record lists, no pull
tehas update --accept-id janit  # as tehas update, and record janit's new user id
tehas update --help           # print the usage of the command, touch nothing
```

Where the new code comes from is `TEHAS_UPDATE_FROM` in `instance.env`:
`release` or `git`. Without it, a host with `~/tehas/current` updates from
releases and a host with a platform checkout from the checkout, so a host
installed before the setting existed goes on as it did. A host with neither
stops with 78 and names the setting. `--to` on a host that updates from its
checkout is refused with 64. Any other word is refused with 78 and
`TEHAS_UPDATE_FROM is not valid: expected git or release`.

### Behind an industry: which goes first

An industry passes on the questions of the factory release it was made with,
and of every release before that. It refuses one it does not know, so a factory
that is newer than its industry can read no issue.

- To move forward, update the industry first, then the factories behind it. An
  industry of 2.4 or later takes a factory to a later patch of its own minor
  without a patch of its own, unless one of three things holds
  ([Withdrawing a plugin version](/tools-releases#withdrawing-a-plugin-version)).
- To go back, take the factories back first, then the industry.

`tehas update` holds to the first of these. With the new version on the host
and before anything is switched, it asks the industry which release it knows.
It goes on when the new version asks the same questions as that release, or
when that release is the new version or a later one. Otherwise it names both
releases, says `update industry first` and stops with 78. The host goes on
with the version it ran.

The version that a host runs is the one that asks, and v2.2.3 does not ask yet:
an update from it goes on whatever release the industry knows. Upgrade the
industry first yourself.

`tehas update --check` asks the same and changes nothing. It downloads nothing
either, so of a version that is not on the host yet it compares the releases
alone, and says that the update stops unless both ask the same questions.

The update does not ask when it goes back to an older version, or on a host
that updates from its checkout. An industry that does not answer, or that is
too old to say which release it knows, stops nothing. A host that runs a build
of your own, whose `VERSION` is no release's tag, is asked about whichever way
it goes: its update can be stopped on the way back too, and no flag passes it.

When a factory is ahead of its industry all the same, the comment on the issue,
the poll's log, `tehas status` and the health file say `industry does not know
a question of this release: update industry first`. Update the industry, then
apply `tehas:ready` again to an issue that was told so.

### Settings tehas 1.0 renamed or removed

`api/renames-1.0.tsv` lists every public name tehas 1.0 renamed or removed. A
row of kind `setting` still set in `instance.env` or in `~/.config/tehas/env`
stops every command of the new version with 78, and the line names the new
key or why the old one went. tehas does not edit the lines: the instance
directory is a checkout of a settings repository. A row of kind `value` names
a value that changed, an exit status among them, such as
`tehas check-product exit=78` that is now 3; [the contract](/contract#exit-statuses)
has every command's statuses.

Before an update installs anything, install.sh asks the new version's console
to judge the instance. When the instance still sets such a row, that check
lists every one of them, one line each with the new key or the reason, and
nothing is installed: `tehas update` and `tehas update --check` exit 78 and
the host stays as it was, drained if it was drained. Edit the lines, then run
the update again. From a release, `--check` reads the release's own console;
from the checkout, `--check` reads the console an earlier build left, so a
real run, which builds first, is what names the rows there. In a checkout moved to
2.4 while the console is still one of 2.3, `install.sh --check` ends with 1 and
`no package tehas-read in the workspace`, and lists no differences: that console does
not know a package with two programs. A real run of `install.sh` is not affected.

The installed version loads the settings too, before it takes the lock. When
that load stops on such a row, it also lists every one of them, the rows of
`instance.env` and of `~/.config/tehas/env` its own `api/renames-1.0.tsv`
names, and exits 78 before install.sh runs.

A feature still being built is refused the same way: its switch set to `on`,
or a line that gives one of its own settings a value, stops every command
with 78 and names the feature, and both checks list every such line at once.

The review loop left core in 2.0 and returns as a plugin. A line of
`TEHAS_REVIEW` or `TEHAS_REVIEW_REPO` still loads, with one warning, and
nothing reads it: take it out. The update stops and removes
`tehas-review.timer` and `tehas-review.service` where an earlier release left
them.

The host panel left core in 2.0, and core makes no host feed. A line of
`TEHAS_TOP` still loads, with one warning, and nothing reads it: take it out. The
update stops and removes `tehas-top.service` and the last
`~/tehas/live/top.json` where an earlier release left them.

### Before updating to 2.4: classic goes

2.4 takes the classic driver away. Every start runs lean, on every host, and
no setting, label or flag brings classic back. Up to 2.3 a host ran classic,
so do this on the old version, before `tehas update`:

1. **Take the driver lines out of `instance.env`.** A leftover
   `TEHAS_LEAN=off` or `TEHAS_DRIVER=classic` stops every command of 2.4 with
   78. The update checks the instance before it switches anything, so it stops
   there too and the host stays on the version it runs. Take the lines out and
   do not change them: 2.3 stops every command with 78 on `TEHAS_LEAN=on` and
   on `TEHAS_DRIVER=lean`.
2. **Give each issue you want worked on its spec block.** Lean plans from a
   `pi-spec v1` block in the issue's text and starts nothing without one; the
   issue then says what is missing. `/plan` of pi-rukas writes the block, and
   so does a plan written over the issue. [The spec block lean
   needs](/new-project#the-spec-block-lean-needs) says what to ask for. [Choosing the
   driver](/operating#choosing-the-driver) says what it looks like.
3. **Look at the approvals that stand.** An approval given on the old version
   names no driver. When something goes on from it after the update, a retry
   somebody answers, the retry after a provider outage or a refresh of its pull
   request, it runs lean and needs the block as a new start does. Where you add
   the block to an issue that is approved already, its text has changed: an
   account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:ready` again.
4. **Take the label `tehas:classic` off.** An issue that carries it starts
   nothing on 2.4, and the issue says so, until an account named in
   `TEHAS_ALLOWED_LABELERS` takes the label off.
5. **Take out the pi-rukas settings that 3.4 does not have.** The sandbox
   image moves to pi-rukas 3.4, and a cycle whose `instance.env` sets one of
   these, whatever its value, is refused with 78 and parked with the setting
   named. The update does not look for them:
   `PI_ENSEMBLE_CLAIM_STALE_MS`,
   `PI_ENSEMBLE_CROSS_GROUP_CONFLICTS`,
   `PI_ENSEMBLE_DECISION_BUDGET_SCOPE_FENCE`,
   `PI_ENSEMBLE_DECISION_MODE_SCOPE_FENCE`,
   `PI_ENSEMBLE_DECISION_TIMEOUT_MS_SCOPE_FENCE`,
   `PI_ENSEMBLE_LEAN_DETECT_VERIFY`,
   `PI_ENSEMBLE_LEAN_DIRECT_COMPLETE_FIX`,
   `PI_ENSEMBLE_LEAN_DIRECT_LENGTH_REBUY`,
   `PI_ENSEMBLE_LEAN_DIRECT_PROOF_FIX`,
   `PI_ENSEMBLE_QUEUE_DEFER_CAP_MS`,
   `PI_ENSEMBLE_QUEUE_HALT_ON_FAILURE`,
   `PI_ENSEMBLE_QUEUE_ORDERING`,
   `PI_ENSEMBLE_REVIEW_CAP_MS`,
   `PI_ENSEMBLE_SKIP_RATCHET` and
   `PI_ENSEMBLE_VERIFY_COMMAND_CRITERIA`.
   A repository that has no `.pi/work.json` needs one with `verify.test`: see
   [the lean driver's settings](/new-project#the-lean-drivers-settings).

Take a `PI_RUKAS_FOLLOW` that names a `release` out of `instance.env` as well.
The update to 2.4 is run by the version installed, and 2.3 refuses every line
from `release:1.1` on, while 2.4 refuses every line before `release:2.2`. A
`commit:` or a `branch:` may stay when it is v2.2.0 or later. After the update
`release:2.2`, `release:2` or `release:3` may go in again; without a line the
host follows the pin of the release.

**The first poll after the update writes, also on a factory that is paused or drained.**
It takes the state labels off issues that are closed, old ones too, as [each poll
does](/operating#pause-and-resume).

**The way back to 2.3.** The server of the read interface goes off first: see
[going back from 2.4 to a 2.3](/operating#backups-and-restore). `tehas update --to` the 2.3 release you came from
goes back, and the host runs classic again. Take the lean lines out of
`instance.env` first: on 2.3 a leftover `TEHAS_LEAN=on` or `TEHAS_DRIVER=lean`
stops every command with 78, because lean was still being built there. Take
`tehas:lean` off the issues that carry it. Take `tehas:refine` off too, before
the units start: 2.3 opens a planning session for it, and there it holds no
start, so take `tehas:ready` or `tehas:blocked` off as well where you want no
cycle. An approval given on 2.4 names lean, which 2.3 does not start: apply
`tehas:ready` to such an issue again after you are back.

### Before updating to 2.0: check the settings

2.0 rewrites no setting. Each line of `instance.env` is either kept, dropped
with one warning because its feature left core, or refused with 78. Before you
update a host to 2.0, check its instance directory against 2.0's own load, in
a checkout of the 2.0 release:

```
cargo xtask config-check --settings ~/tehas-instance
```

It runs the checks `tehas update` runs on the settings before it installs:
the load, the settings every instance sets itself, and the models
`models.json` lists. It prints one line for each setting 2.0 drops,
`dropped <NAME>: <reason>`, as the load's own warning names it, and one for
each finding, `fail <NAME>: <why>`, then `pass` or `fail`. It exits 0 on a
pass and 78 on a fail, and 78 before it reads anything when `--settings` is
missing or names no directory. It reads only the instance directory: no
adapter, Docker or git, and no writes.

`--env <file>` stands a file for the host's `~/.config/tehas/env`, for a
program that renders instance directories for many factories, or a test
suite, where the host's file is not at hand:

```
cargo xtask config-check --settings ~/tehas-instance --env host.env
```

The file is read as tehas reads `~/.config/tehas/env`: `NAME=value` lines,
an `export ` in front, blank lines and `#` comments. Its settings are given
to the load as the host's file gives them, so a `TEHAS_MODEL_KEY_<NAME>`
that `models.json` names counts as set. A line `NAME=<redacted>`, the
marker unquoted, means the setting is set and its value is not shown: it
counts as set and its value is not checked. No working file holds that
line, since a shell that sources it stops at the `<`. Quoted,
`NAME='<redacted>'` is an ordinary value and is checked like any other.
Every other value is checked against its rule. `TEHAS_HOME` and
`TEHAS_INSTANCE_DIR` are checked and not used: `--settings` names the
directory and no home is read. The check fails with 78, before the load,
when the file has a line that is no assignment, a value a shell would
expand, a name that is not a [host setting](/tools#host-settings) or
`TEHAS_MANAGER_VERSION` or `TEHAS_MANAGER_NAME`, or a value its rule
refuses. A missing file is 78
before anything is read. The output names settings and lines by number,
never a value.

A required `PI_ENSEMBLE_*` setting that is not set fails, and its line adds
that a manager which renders `instance.env` for the factories it runs
supplies it: for such a factory, check the `instance.env` the manager pushes,
not its raw instance directory.

A pass does not promise the update goes through:

- without `--env`, the credential file is not read. A `GH_TOKEN` line, or a
  setting `api/renames-1.0.tsv` lists, in `~/.config/tehas/env` still stops
  2.0, and a key `models.json` names fails as not set;
- who owns the files is not judged. The update refuses settings another
  account can write;
- a finding can hide what comes after it. The load stops at its first
  refusal, which can come before it warns of dropped settings, and the
  required settings and models are checked only after a load that passes.
  Run the check again after each fix, until it passes.

Take the dropped lines out when it suits you; fix the refused ones before you
update.

### From v0.30.x, v0.31.x or v0.32.x

1.0 updates a host on any v0.30.x, v0.31.x or v0.32.x release, with
`tehas update`. That run is the old release's own: it reads the repository
and the key the old release reads, and they are the ones 1.0 is published
and signed with. It asks 1.0's settings check before it switches
`~/tehas/current`, so an instance that still sets a renamed setting stops with
78 and nothing switched. The check lists every such line of `instance.env`
and `~/.config/tehas/env` at once, with every line of a feature still being
built. From 1.0 on, the repository and the key are the ones
built into tehas, and `versions.env` and `~/tehas/release/minisign.pub` are
no longer read for them.

A v0.30.x host can name only a release candidate or the release:
`tehas update --to v1.0.0-rc.1` or `--to v1.0.0`. Its update does not take an
alpha or a beta. A v0.31.x or v0.32.x host takes any of them when `--to`
names it. To try a beta from v0.30.x, update to v0.32.0 first.

v0.31.x and v0.32.x already refuse every setting 1.0 renamed or removed, so
an instance that loads there needs no rename. A v0.30.x instance does.
The steps a person takes, drain first, and every name 1.0 renamed or removed
are in [Updating from 0.30.x to 1.0](/operating#updating-from-030x-to-10).

**Known limit.** A program that manages the factory and writes 0.30 names
into the factory's `instance.env`, such as `TEHAS_TICKET_CONCURRENCY`, stops
the update with 78 and switches nothing: v0.31.x and later refuse the old
name, and the manager writes it again on each upgrade. `TEHAS_INDUSTRY_VERSION`
in `~/.config/tehas/env` is the one 0.30 name that is ignored, not refused.
Until the manager writes 1.0's names, such a factory cannot be updated
through it. industry writes them from v0.36.1 (tehas-industry#1405): it
writes `TEHAS_MAX_CYCLES` for a tehas from v0.31.0 on, betas included, so a
factory it manages takes v0.32.0 and then any 1.0 release.

### From a release

Releases are read from the repository built into tehas, the
`TEHAS_RELEASE_REPO` line of `host/versions.env` when the release was built.
An instance may name another, owner/name on the code host, with `TEHAS_RELEASE_REPO`
in `instance.env`. The `versions.env` on the host is not read for it: a
release writes that file, so it cannot choose where the next one comes from.
The repository was `tehas-app/tehas` before 2.0. An instance that still
names it updates from it while github.com redirects the old name, and each
update, `--check` included, says `release: the repository tehas-app/tehas
is now tehas-app/tehas-factory`: remove the line or name the new one. An
update from the checkout says the same of its `origin`, as "From the
checkout" says.
The list and the download ride the App's own token when the instance names
`TEHAS_RELEASE_REPO` and the app is installed on that repository. Otherwise
the reads go out as nobody, so a repository the app is not installed on has
to be public. The token goes to the code host's API host alone: a redirect to the
store of the file does not carry it, it stands in no program argument, no
log line and no file but the kept release token of mode 600, and a refused
or expired token ends the read with its cause: when the code host refuses the
token the update does not try again as nobody and hide the reason
(tehas-app/tehas-factory#5622). The token command says when the app is not
installed on the repository, and then the read goes out as nobody. A token
that cannot be had for any other cause, such as the code host not reached, a key
that cannot be read, another command holding the token's lock, or a token
command that cannot be run, is said on a `tehas: warning:` line with the
command's own words, and the read goes out as nobody once: a public
repository still updates. `tehas status` reads the newest release the same
way.
Behind an industry the gateway mints a token for its own repository alone,
so behind one the release repository has to be public.

Where even the read as nobody finds nothing, the name is wrong or the
repository is private, and github.com answers the same for both; `tehas update`
then exits 1 and names the cures: install the app on the repository, make
it public, or take the line out of `instance.env` and update from tehas's
own releases. Where the token could not be had for another cause, it names
that cause again in place of the app's absence: put that right, make the
repository public, or take the line out. Nothing is changed: the version installed and the settings
stand as they were. The sha256 and the signature are checked the same on
every road.

A failure of the code host's fails the update as it is.
The list reads every release, and each of the three files is
fetched alone through a scratch directory under the system's temporary
directory; a file over 1 GiB is refused before it is fetched, and one served
at another size is refused. A file is fetched from
the code host's API and its file hosts alone, following at most two redirects.

The newest is the newest release, never a prerelease (`vX.Y.Z-alpha.N`,
`-beta.N` or `-rc.N`): a plain `tehas update` passes over them, and a host
installs one only when `--to` names it. They come in the order alpha, beta,
rc, then the release, so a host on `v1.0.0-beta.1` moves on with a plain
update once `v1.0.0` is out, and stays where it is until then. While it
is ahead of the newest release, `tehas update --check` says so rather than
naming the older release as the newest, and names the newest prerelease of
its own version when there is a newer one, such as `v1.0.0-beta.2`, for
`--to` to move to. It does not offer to move back. `tehas status
--json` names the release a host runs and the commit it was built from in
`versions.platform`.

A host that runs from its platform checkout, with no `current` yet, moves to
the newest too, unless the checkout's tag is newer than the newest release, as
a prerelease can be. Then it moves to the release of that tag, and when that
tag is not published it changes nothing and exits 1.

`tehas update --check` prints the version installed, the newest, and the notes
of each release between them: its section of the changelog, with its
`Adopter action`. Going back with `--to`, it prints the notes of the releases
that would be undone. Then it runs `install.sh --check` of the version
installed. It downloads nothing, changes nothing, and exits 3 when there is a
version to move to.

A host that moves from 2.3 or older to 2.4 changes its driver: see [Before
updating to 2.4](#before-updating-to-24-classic-goes) first.

`tehas update` and `tehas update --to vX.Y.Z` then:

1. refuse an instance that follows a pi-rukas line its own `instance.env`
   sets when the target's sandbox image does not run on that line: such a line
   gives the host the target's programs with no image that can run them, and
   every issue started is parked. From 2.4 the image runs the lean driver, so
   the line is `release:3`, `release:2` or one of their minors from 2.2 on; an older line, a
   later one and a bare `release` are refused (the pi-rukas row of the
   [update contract](/contract)). 2.1 to 2.3 take a line from 0.17 up to 1.0,
   and 2.2 and 2.3 refuse a later one, also on the way back. The refusal names
   the line to set, or you can drop the line and follow the pin the target
   ships with. From 2.3 to 2.4 no line passes both versions: drop it.
   It stops with 78 with nothing fetched and nothing switched.
   `branch:` and `commit:` name no line, so step 5 judges them;
2. download `tehas-factory-<version>-linux-<arch>.tar.gz`, its `.sha256` and its
   `.minisig`, unless that version is still on the host. For a version before
   v2.2.0-alpha.8 the file is `tehas-<version>-linux-<arch>.tar.gz`, the older
   name. The version alone says which of the two it is: a release without that
   file stops the update, and the other name is not tried. `<arch>` is the
   architecture `uname -m` answers. Releases are built for `x86_64` only,
   with `amd64` read as that. A machine whose `uname -m` says anything else,
   `aarch64` among them, has no release to download and stops with the words
   it answered, before anything is fetched;
3. check the tarball against the `.sha256` and the signature against the key
   built into tehas, `host/release/minisign.pub` when the release was built,
   never `~/tehas/release/minisign.pub` or a key in the download. An instance
   that names another repository still checks with this key. The signature's
   trusted comment has to name this version and this file, whole: a file that
   the release key signed under another name or for another version is refused.
   A download that fails one of these checks is not unpacked. With
   no `minisign` on the host it stops (`sudo apt-get update && sudo apt-get install minisign`);
4. unpack it into `~/tehas/versions/<version>`, refusing a tarball that holds
   anything but files and directories under the one folder of its name,
   `tehas-factory-<version>/` or `tehas-<version>/`;
5. behind an industry, ask it whether it can serve that version, and stop with
   78 and nothing switched when it cannot: see
   [which goes first](#behind-an-industry-which-goes-first);
6. check the instance against that version's own console. A setting it
   requires and the instance lacks is named with the value of the release's
   `instances/example/instance.env`, and the update stops with 78 with nothing
   switched. The check runs under a limit of 120 seconds and reads at most
   64 KiB of what it says: one that runs out of time or says more stops the
   update with 1, nothing switched. From 2.1 the check also refuses the
   pi-rukas line of step 1, so the first update from 2.0, which the 2.0
   console runs with no step 1 of its own, still stops here with the line to
   set and nothing switched. From 2.4 it also reads the version of the
   pi-rukas that a `commit:` or a `branch:` in `instance.env` names, in the
   host's clone of pi-rukas, and fetches the commit there when the clone lacks
   it. One older than v2.2.0, or one whose version cannot be read, stops the
   update with 78 before anything is switched and before an image is built,
   and the running factory goes on as it was. The message names the setting,
   v2.2.0 as the oldest that works, and what to write: `release:2.2`, a commit
   or a branch of v2.2.0 or later, or no line at all, which follows the pin of
   the release. On an update from 2.3, `release:2.2` is refused in step 1: write
   a commit or a branch, or no line. When the version cannot be read, the
   message says why: a version with a suffix, such as 2.3.0-rc.1, is named, and where GitHub gave
   no answer it says to try again. A `TEHAS_` key in `instance.env` that the
   version never names is warned about, and a key the version's tree could not
   be searched for is named in a warning of its own;
7. ask that version's own `libexec/store` whether it reads this host's store,
   with the dry run `install.sh` asks again before its first copy. A version
   that brings the store to a newer schema says so in one line, and that there
   is no way back on the same data. A version that cannot read the store, as
   going back to an older one finds after such a move, stops the update with 78
   and nothing switched, and names the copy in `state/backup/` to go back on:
   see [Backups and restore](/operating#backups-and-restore). A store that gives
   no answer stops it with 1, nothing switched;
8. point `~/tehas/current` at the version, and run `install.sh` and its
   follow-ups from there, as an update from the checkout does. The commands and
   units are the copies `install.sh` makes from that tree. When `install.sh`
   stops before it installs anything and says `nothing was installed`, for
   example because the version's store cannot write its copies,
   `current` and the uid tag of the sandbox image are put back where they were
   (`release: install.sh did not finish <version>, so current is <version>
   again`), so a plain `tehas update` installs the version the host ran. A
   host that ran from its checkout loses `current` again, with the version's
   line in `state/release-history` and its tree in `~/tehas/versions`. An
   `install.sh` that
   fails after it began to copy, or runs out of time, may have installed the
   version's files and migrated the database, so `current` stays on that
   version and the next `tehas update` finishes it.

The sandbox image a version ran with keeps the tag
`tehas/pi-rukas:release-<version>`. Going back to a version that still has one
puts that image back under the uid tag and builds nothing, unless its
`tehas.layer` label is not the sum of the instance's `sandbox.Dockerfile` as
it is now: then it is not put back, and the build `install.sh` owes runs. The version
`current` names and the two switched to before it stay in `~/tehas/versions`,
in the order `~/tehas/state/release-history` records; older ones are removed
with their image tags.

A release from 2.2 on that does not carry the adapter component it pins, its
tables or its kit is refused with 78 before `current` moves, and by its
`install.sh` before the first copy (the first update from 2.1, and a release
whose own console cannot say what it carries, move `current` and put it back), with the missing part and what to do named;
a checkout, and a version before 2.2 that `--to` goes back to, are not held to
this. `--to` a version before 2.2 is refused with 78, with nothing changed,
where `instance.env` names an upstream: the industry of that factory takes it
back, in three steps:

1. On the industry's host, take `adapter_client_cert` and `adapter_client_key`
   out of `factories/<project>/factory.toml` and commit that, then run
   `industry factory upgrade <project> --tag <version>`. It gives the factory the key
   of the adapter's app, runs this same update on it and stops.
2. On the factory's machine, root runs the lines the refusal prints: they
   clone root's copy, or fetch it, and run `bootstrap.sh plugins <user>
   --upstream direct` of the version that runs, which takes the upstream's
   credentials off the adapter host, then of the version gone back to (see
   [Root runs its own copy](/bootstrap#root-runs-its-own-copy)). The older version installs nothing while root's unit names an
   upstream that `instance.env` does not, and without `--upstream direct` the
   unit keeps it. Then put back the copy of the state store that the stop
   named (see [Backups and restore](/operating#backups-and-restore)).
3. Commit the change of `factories/<project>/factory.toml` that the first run
   left, which names the version: the command refuses a checkout with it
   uncommitted. Then run the industry's command again.

While the two settings are still there the command pushes the upstream's lines
first, so it ends with the same 78 and leaves the factory drained. No industry
takes a factory below v2.0.0.

`~/tehas/state/update-hold` stops a plain `tehas update`. `--to` names its
version and runs with the hold there.

### Accounts by user id

A login on github.com can be renamed, and a login that was freed can be registered by
someone else. So a login alone does not say who applied a label. Before
anything moves, `tehas update` asks the adapter for the user id of each login of
`TEHAS_ALLOWED_LABELERS` and the millwright (`GET /users/<login>`)
and records the pairs in `~/tehas/state/account-ids`, one
`<realm> <login> <id>` a line, the realm `code-host` for these logins
(`tickets` is a split setup's tracker). A line of 1.x, `<login> <id>`, is
read as the code host's, and the update writes the file once in the new
form. `install.sh` does the same before its first copy. The pair of a login
taken off the list stays, so the login, listed again, must still be the same
account. What to do when a person leaves or renames their account stands with
[the setting](/tools#instance-settings). On the upstream path the update records the project pin (when none
is on record) and then the ids through the mint, and when no token can be
minted it stops with 78 before anything moves. A first install with an
upstream has no unit running yet that could mint, so `install.sh` asks again
at its end. When that fails too, it ends well and says that no user id is
recorded and that `tehas update` records them: until then no label, no answer
and no comment of anyone counts.

`install.sh` asks through the adapter program of the release it installs, not
the older one still in `~/tehas/libexec`. It asks the one in `~/tehas/libexec`
when the tree it runs from carries no adapter, as a checkout does, or when
another account can write to the release's `libexec`, which it then says; with
no adapter there either it stops with 78 and asks no `gh`, as below. On the first update from 2.1 with an
upstream named, the adapter host that runs is still 2.1's, so `install.sh`
asks with the token the update had minted just before, kept in
`state/github-cycle`.

An app's bot is recorded under its whole login, `<slug>[bot]`, and a
person or an organisation under its login. An organisation and the bot of an
app with its name are two accounts, each with its own pair. A file written by
an older tehas keeps a bot under its bare slug, which is also the login of an
account of that name, so tehas does not read that pair as either:

- When the factory's bot, the millwright or a listed bot has no pair of its
  own and its bare slug has one, the dispatcher stops with 78 and names
  `console ids record`, no listed login counts, and no account is the
  factory's own. `tehas update` runs the record.
- The record writes the bare pair under the bot's whole login when it holds
  the id the adapter gives the bot. A bare pair with another id stops it with 78
  and names both ids, unless the id is the one the adapter gives a listed login of
  that name. If the bare pair was the bot,
  `tehas update --accept-id <slug>[bot]` records the bot's id; the bare pair
  stays.

From then on a label, an answer to a question and a
comment count only when the account that made them carries the recorded id
(`user.id`, `actor.id`, or GraphQL's `databaseId`). An account with the
login and another id, or with no id at all, does not count: the dispatcher
reads it as `<login>#<id>`, which no list matches, and says why on standard
error. With no id recorded for a login, nothing of it counts until
`tehas update` records one. An account counts as a listed login of its own
kind only: a person or an organisation is not the listed bot of its name,
nor a bot the listed person. Logins on github.com are one account in any case, so
within a kind the check ignores ASCII case: `Alice` is checked against the id recorded for
`alice`, and does not count with another id. A file that gives one login
two different ids in two cases cannot be read, as below. `tehas update`
records ignoring case too: a pair of the login in another case is its pair, so a change of
case in the settings meets the check below, and the recorded pair is kept
under the login as the settings write it, in place of every other case.

For a comment on an issue this goes for its last editor too: one that a listed
account wrote and another account edited is not the listed account's word. An
edited comment whose editor GitHub does not name is nobody's word: it answers
and starts nothing, a hold in it holds, and the writer says it again in a new
comment. A retry leaves such a comment out too, on the issue and in a pull
request's conversation. For a review and a note on a file only the writer is
known: anybody with write access to the repository, an app or a workflow with
that right too, can change a person's note before a retry, and the changed
words go in under that person's name. The dispatcher's log names each note a
retry takes that was edited, with its link; for a review GitHub gives no time
of an edit, so none is named.

A hold comment ends a retry chosen before it whatever its id, since it starts
nothing. Against an approval, a hold comment of a listed account counts by its
recorded id, or while the id is missing or none is recorded. With another id
it holds only where that account has at least triage access to the repository,
as any other account's does.

The millwright answers as its app alone: a person whose login is the app's bare
name is not it.

It goes for a change of an issue too. A listed person who edits an issue or
gives it a new title leaves an approval by label as it was. The same change by
an account with that login and another id, by one that came without an id, or
by a listed person with no id on record holds the issue: it starts nothing
until the login counts or a person applies the label again. Where tehas took
the label off meanwhile, as from a part of an approved epic, only the label
applied again starts it. A `tehas start` holds only for the title and text it
was given on, whoever changes them. Every edit since
the approval is read, not only the last, and in a part of an approved epic its
author as well. A `tehas:blocked` label and an open pull request still hold
their issue whatever the id. `tehas update` records the id of everybody the
settings name, or stops before it installs anything, so after it nobody listed
is without one. A login you add to `TEHAS_ALLOWED_LABELERS` later has none
until the next `tehas update`.

A reply, a park's choice, a `tehas:blocked` comment, a finish's reason or a
comment for a retry that does not count, and a change that holds the issue,
stays on the issue, and tehas writes nothing on GitHub about its id. The newest
reply decides, at a park the newest that names a choice: while a listed login's
newest reply has no id, none is recorded for it, or who edited it is not known,
no older reply acts either, and the issue waits. A reply with another id is
skipped, and an older one that counts still acts. The dispatcher's log names
the login, the reason and what to do. While the issue waits for a reply, a
park's choice or a `tehas:blocked` comment, or a change holds it,
`tehas status` says the same on the issue's line (`held` with `why` `account`
in [`status --json`](/api#tehas-status---json)). A poll with no room for a cycle
says all of it too. A finish of the millwright's that was refused for such a
change has a line of its own, which stays after its label came off, until the
finish is asked for again, a cycle of the issue runs or the issue is closed. The
list of what needs a person in the industry does not say it yet, so look here
when an answer seems to be ignored:

| What it says | What to do |
|---|---|
| No user id is recorded for the login, as on a host whose first install could not ask for the ids, or whose `account-ids` was deleted | `tehas update`, which records it and prints each login with the user id it records for the first time. It takes the account that has the login now, so [look first whose account it is](#look-whose-account-it-is). If it is not that person's, take the login out of `TEHAS_ALLOWED_LABELERS` before the next `tehas update` |
| The comment or the change came without a user id | `tehas update` helps only where it brings a newer adapter. Nothing else on this host does: the adapter gives no id for the account, as for one that is gone. For a comment, another listed person writes a new one. For a change, a listed person applies `tehas:ready` again, which approves the issue as it is; a finish the millwright asked for runs when a listed person asks for it. On an issue with more than 100 comments an older adapter names an account without its number; the dispatcher then reads the newest comment of each listed account by itself for it |
| The login has another id than the recorded one | [Look first whose account it is](#look-whose-account-it-is): after the login changed hands it is another person's. Only if it is the same person, `tehas update --accept-id <login>`, for an app `<slug>[bot]`, as the log writes it |
| Who edited the comment could not be read | Write a new comment |
| One is an app and the other is not | Nothing, unless the settings mean this account |

In each case [`tehas answer`](/api#tehas-answer) on the host answers a waiting
question at once. The next poll reads the comments again, so a reply that
counts after the update needs no second one.

A bot listed in `TEHAS_ALLOWED_LABELERS` no longer counts in 2.0: only the
millwright (the factory's own app, or the app `TEHAS_MILLWRIGHT_APP` names) is
a listed bot. A bot listed bare there loses its approvals, with only doubted
lines (`<login>#<id>`) in the log. The list takes logins only (a `[` is
refused), and a bare name is now the key of a person or an organisation of
that name, so a bot app's label events do not count for it, where 1.x folded
the bot onto the bare name. This narrows who counts and fails closed. If that
bot should approve, it can only as the millwright (`TEHAS_MILLWRIGHT_APP`, in
`host/docs/operating.md`); otherwise take it out of the list.

Which logins are allowed is matched ignoring ASCII case, by the dispatcher
as by `tehas plan`, `tehas dev` and a cycle started by hand.

- A login that does not resolve stops `install.sh` and `tehas update` with 78
  and names it. Take it out of the settings or correct it.
- A login whose id is not the recorded one stops them with 78 and names both
  ids: the login may have changed hands.
  [Look whose account it is](#look-whose-account-it-is). If it is the same person,
  `tehas update --accept-id <login>` records the new id. If not, take the login
  out of the settings.
- A file whose lines only end in spaces, tabs or carriage returns is read as
  the pairs it holds. The ids are checked against those pairs as above, and
  only when the check passes is the file written back in its plain form.
- A file that cannot be read with certainty stops them with 78 before the adapter
  is asked, and nothing is written. The message names the file, the line if
  there is one, what is wrong and how to repair it:
  - A line that is not `<realm> <login> <id>` (or 1.x's `<login> <id>`)
    with one space between, a realm that is not `code-host` or `tickets`, a login that
    is not a valid login, an id that is not a number, a login given two ids
    in one case or two, or text that is not UTF-8: fix or remove that line,
    then run `tehas update`.
  - A link or other file that is not a regular one, a file over 64 KiB, or
    a file that is there but holds no pairs: make it a regular file of
    `<realm> <login> <id>` lines, or remove it, then run `tehas update`. A removed
    file is recorded afresh, as on a first install, with no recorded id to
    check against.
  - A file the factory's user cannot read: give it back read and write for
    that user, then run `tehas update`. Do not remove it; its pairs are what
    the ids are checked against.
- Until the file is repaired no listed login counts: the dispatcher and the
  cycles say on standard error that the file cannot be read. The dispatcher
  counts no answer to its own questions: it skips the questions on each poll,
  holds a parked issue whose Retry it would read, and its log says the bot's
  user id cannot be read. Only a file that is not there leaves the bot known
  by its login, as before the first record.
- An adapter that cannot be asked stops them with 78 as well, before anything is
  installed.
- The ids are asked of the adapter program, started as a child host: the
  release's own, or the one in `~/tehas/libexec`. With no adapter program
  there they stop with 78 before anything is installed, ask no `gh`, record
  nothing, and name the cure: install the adapter host, which a release
  install puts in `libexec/tehas-adapter`, then run again. An install from a
  checkout carries no adapter, so it needs a home where a release install has
  put one.
- The child is lent a `GH_TOKEN` of the environment where one stands, and
  otherwise the app's token, made from its key as `tehasbot adapter-token`
  makes it. A `GH_TOKEN` line in `instance.env` stops every command before
  that. A token that cannot be made stops them with 78.

#### Look whose account it is

Do this before you put a login on `TEHAS_ALLOWED_LABELERS`, before
`tehas update` records a login that has no id on record, and before
`--accept-id`. `gh api users/<login> --jq .id` prints the id of the account
that has the login now. That alone does not say whose account it is. Compare it
with an id from a time when you knew that the account was that person's:

- The person's pair in `~/tehas/state/account-ids`. An account keeps its id when
  it is renamed, and the pair of the old login stays in the file, so the new
  login must have the id of the old one.
- An old comment of that person on one of your issues:
  `gh api repos/OWNER/REPO/issues/comments/ID --jq .user.id`, with the number at
  the end of the comment's link, after `#issuecomment-`, as `ID`.

The same id is the same account. Another id is another account, whatever its
name: accept it only when the person tells you, by another way than that
account, that it is theirs. With nothing to compare, ask the person for the id
in the same way.

### From the checkout

It runs, in order and one line per step: a `git fetch` and a fast-forward of
the platform checkout (`$TEHAS_HOME/platform`, in the example
`~/tehas/platform`), then `install.sh`, then the follow-ups install.sh asks for.
An argument it does not know, or `--help` with another one, is refused with
exit 64 before the settings are read. The settings are checked next against the
one required list, which tehas-core holds (`console/core/src/settings.rs`):
`tehas_load` hands it to `lib/config.sh` as `_tehas_required`, and
`tehas_require_instance_settings` checks it. install.sh, `console run`, tehas
setup and the dispatcher check the same five. A poll adds the three a load
always leaves set that it cannot act by without - `TEHAS_HOME`,
`TEHAS_INSTANCE_DIR` and `TEHAS_MAX_CYCLES` - and names them too, so an
instance with a required line still commented out stops with 78 before git runs. After a fast-forward the settings are checked
by the code it pulled: a checkout has no console of its own yet, so install.sh
builds it first and a change that adds a required setting stops with 78 there,
before anything of the host changes. The checkout must be on a branch and have nothing uncommitted, and
only a fast-forward is done: local commits of its own, or a branch that was
rewritten on the remote, are left for a person. Only the remote's default branch
is updated, because nothing reaches it without a person: a checkout on another
branch, or one whose `origin/HEAD` is not set, changes nothing and exits 1. To
install another branch, run `./install.sh` in the checkout by hand.
`git remote set-head origin --auto` sets `origin/HEAD`.

When the URL of the checkout's `origin` names `tehas-app/tehas` on github.com,
the name the repository had before 2.0, the update still fetches from it
while github.com redirects the old name, and each run, `--check` included, says
`checkout: the repository tehas-app/tehas is now tehas-app/tehas-factory`,
naming the checkout whose origin still names the old one: set its URL to the
new one. The URL is read as written, and the update never rewrites it.

While `~/tehas/state/update-hold` exists it changes nothing and exits 1, naming
the file; `--check` says the hold is there and reports as usual. A file that
cannot be read is taken as a hold too: only the file's absence lets a plain
update through. The file is how a host is kept on an older release: see
[Rolling back tehas](/host#rolling-back-tehas).

One update runs at a time. A real run holds `$TEHAS_HOME/state/update.lock`,
and so does a real run of `install.sh`; a second one started while the first
holds it waits for it, and if it is still held prints
`another update is running`, naming the seconds it waited, and exits 1 before
git, install.sh, Docker or systemd is called. The wait is
`TEHAS_UPDATE_LOCK_WAIT` - a whole number of seconds, 10 by default, 0 to
refuse at once, at most 300. Any other value stops both commands with 78
before the lock. It is a [host setting](/tools#host-settings), read from the
environment, not from `instance.env`, and both commands ask the console for it
(`console update wait update`). A first `install.sh` from a checkout has no
console yet and waits 10.
The update hands the lock to the install.sh it runs, and to nothing else; the
wait covers a run started right after one that failed and left the lock held a
moment by something it had started. `--check` takes no lock.

The console does all of the update, the lock and install.sh included:
`libexec/update` asks it whether it answers and execs it. A console that does
not start stops an update with exit 1, see [tehas update says the console does not answer](/troubleshooting#tehas-update-says-the-console-does-not-answer).

That pre-check covers the required settings only. The rest of the instance
contract - `models.json` readable, valid JSON, listing the models the settings
name, and the settings directory writable by nobody else - is install.sh's, and
install.sh answers it with 78 before it copies a file.

After the follow-ups, pi-rukas. Where the installed `versions.env` sets
`PI_RUKAS_FOLLOW`, the update runs `sandbox/build.sh --if-moved`, which
rebuilds the sandbox image only when the commit it names (from a checkout
the newest release tag of the line, from a release the commit it pinned) is not
the commit the image was built on, or when the
instance's `sandbox.Dockerfile` is not the one the image was built from. It does this also when no file of tehas changed, and
skips it when this run built the image already or a step failed. An image that
cannot be moved, for example because upstream has not published that commit's
image yet, makes the update exit 1. `--check` runs `build.sh --check` and
exits 3 when the commit moved; a build check that fails or gives no answer
makes it exit 1, and 78 when the instance's settings do not load. See
[pi-rukas comes from upstream](/host#pi-rukas-comes-from-upstream).

The follow-ups are steps named by id in the console, which install.sh prints as
`next: <step line>` and this command runs as its own steps rather than as shell
text. The arguments belong to the step, and the console says which ones each id
accepts and which of them it requires:

| Step                        | install.sh asks for it when         | tehas update runs it when                                        |
| --------------------------- | ------------------------------------ | ----------------------------------------------------------------- |
| `units <unit>...`           | a unit file changed                  | systemd reloaded its unit files, and the unit is active: restarted, never enabled |
| `sandbox`                   | `sandbox/` changed, or `versions.env` changed in a line the image build reads: one named `SHELLCHECK_`, `JQ_`, `TSC_`, `PLAYWRIGHT_`, `RUST_`, `RUSTUP_`, `CBM_`, `PI_`, `CTX7_`, `PARALLEL_CLI_`, `NODE_`, `GH_`, `BUN_`, `VIPUNE_` or `OO_` | always                                                            |
| `docs --force-recreate`     | `edge/docs.*` changed                | its container is running: recreated with that flag                 |
| `edge --force-recreate`     | `edge/router.*` changed              | its container is running: recreated with that flag                 |

Both containers are recreated rather than just brought up, because what changed is
the Caddyfile they mount and Caddy reads its config when the process starts:
`docker compose up -d` alone leaves a running container with an unchanged service
definition serving the config it loaded at its start.

A real update also brings the dispatch timer's drop-in in line with
`TEHAS_POLL_SECS`: it writes
`~/.config/systemd/user/tehas-dispatch.timer.d/poll.conf` for a value other than
120, removes it at 120, and leaves it alone when it already says what the
setting says. A drop-in that changed adds the step `units tehas-dispatch.timer`,
so the timer restarts on its new times where it runs, and a restart that fails
stays owed. A value out of bounds stops the update with 78 before the drop-in
is touched.

A service the host does not run is left alone, so an update adds nothing to it.
Whether one runs is asked of Docker and of systemd, and only their answer counts
as an answer, never their exit status on its own. The `units` step asks systemd to
reload its unit files before it restarts anything - a unit file copied onto the
host is not in effect until that has happened - and only silence next to exit 0
means the reload did: a reload that failed, or answered with text, stops the step
and leaves it owed rather than report a changed unit as applied. `is-active` is
asked without `--quiet` so that systemd names the state, and only its own state
words are read: any state of the active family (`active`, `activating`,
`reloading`, `refreshing`, `maintenance`, `deactivating`) restarts the unit,
`inactive`, `failed` and `unknown` (systemd has no such unit on this host) leave it
alone. An answer that is none of those - no user bus, or a `systemctl` wrapper that
prints an error and still exits 0 - stops the update with exit 1 instead of
reporting the service as absent. Liveness is asked of Docker with `docker ps
--filter label=com.docker.compose.project=...`, which needs the project name each
compose file pins.

A step line whose id or arguments are not ones this version of tehas defines is
not run: it is named in a `WARN:`, stays in the record of steps owed, and the
command exits 1, so a producer and a consumer that have drifted apart cannot both
stay green while a step nobody performed is treated as done. The units on a step
line are checked as unit names and against the units this version of tehas
installs, so a step line cannot name some other unit of the host's for an update
to restart. Once install.sh has run, the console it installed reads its answer and
runs the steps, so a unit the new version adds is restarted by the update that
installed it. A `--to` below the release that moved this into the console installs
one that cannot, and `libexec/console.prev`, which install.sh keeps, finishes that
run. A compose line that leaves out its flag is refused for
the same reason: `docker compose up -d` without `--force-recreate` is the weaker
action, and running it would renew nothing while the step was counted as done.

The record itself is read before anything runs, and a record this account cannot
open stops the update with exit 1 rather than reading as "nothing is owed":
steps somebody else recorded would otherwise be replaced with what this run
happened to know. Each rewrite of the record goes through a temporary file moved
over it, so a run that died mid-write leaves the old record rather than half of a
new one.

**Steps owed.** install.sh records each follow-up as it copies the file that calls
for it, in `$TEHAS_HOME/state/update-pending`, and `tehas update` takes a line off
the record only once it has run. A record that cannot be removed after the last
step fails the run with exit 1, naming the file. That record is what makes an
update complete: a run that stops partway, or an install.sh that died with half
its files copied, leaves the rest owed instead of losing it with install.sh's one-shot report of
what changed - the next run compares again and finds those files matching.
`install.sh --check` reports the record as `Follow-ups: NOT DONE` and exits 1
while any of it is left, including a step line no version of tehas here knows.
Steps run in a fixed order - systemd, the sandbox, docs, edge, labels - whatever
order the lines were recorded in, so a step owed from an earlier run does not jump
ahead of this run's unit reload. With an upstream named the labels step makes no
labels: it says that this release leaves the labels out and that industry create
and upgrade make them, and is done. A hand-run install.sh leaves the same record
behind; running `tehas update` finishes it, and repeating a renewal that has
already happened is harmless. A hand-run install.sh prints its own report only for
what its files changed: when they all match it says `tehas is up to date` even with
steps still in the record, so `install.sh --check`, or `tehas update --check`, is
what names them. There is no command that marks a follow-up done by hand; running
`tehas update` runs it again and clears it. `tehas setup` runs the follow-ups
its install recorded the same way and takes them off the record, so a fresh
setup leaves none; with `--no-build` the sandbox image stays owed.

**`--pending`.** `tehas update --pending` runs the lines that record holds and
nothing else: it takes the update lock, reads `$TEHAS_HOME/state/update-pending`,
runs each step in that order, drops each line as it runs, and calls no `install.sh` and no git command but the `git config` of the bot's identity named below. That is the half of an
install a program can finish on a host the other three forms refuse: a checkout
at a release tag has no branch to fast-forward, and a remote that is a local path
can stop answering, while the copies `install.sh` made are already in place. It
asks nothing of the checkout or of a remote, and fetches nothing but the mint of
the owed ids below, so it needs neither: a host with no
`~/tehas/platform` and no `~/tehas/current` runs it, where a plain update would
stop with 78 naming `TEHAS_UPDATE_FROM`. A hold does not stop it, because it
moves nothing. An empty record prints `update: nothing is owed` and exits 0; a
step that fails leaves its line in the record and the run exits 1, so the next
run has the same work list; a line no version here knows is named in a `WARN:`,
stays recorded, and exits 1. `--pending` with `--check` or with `--to` is refused
with 64, before the settings are read. When an upstream is named and the ids of
the accounts are owed, `--pending` first records them and the pin through the
upstream's mint and gives git the bot's identity, keeping one that stands; it
can then end 78 as `tehas update` does, also when the adapter host refuses the
mint, which it names. When no adapter host answers to mint a token through the
upstream, it ends 75: nothing was recorded and no follow-up ran, and the same
`--pending` finishes them once the adapter host answers. With the ids on record
it asks no mint. On a host with no bot login, neither a `TEHAS_BOT_LOGIN` line
nor `state/github/login`, the bot owes no id and git no identity of it: only the
logins that are set are asked about, so with theirs on record `--pending` runs
the recorded follow-ups offline, asks the adapter host for nothing, and ends 0
when they pass. A host with a bot login whose id is not on record still records
it first.

Every call outside the command has a limit, and hitting it fails saying how long:
120s for the fetch, 1800s for install.sh (copies, dependency check and its one
call to a remote), 180s for Docker, 60s for systemctl, 7200s (two hours) for the
sandbox build. A build that is an owed follow-up and is stopped at its limit
stays owed, and `tehas update --pending` runs it again. An `install.sh --check` stopped at its limit has copied nothing, and the
line says so. `tehas update --check` does not run the shell tests; run
`./install.sh --check --tests` by hand for them.

`--check` contacts the remote with `git fetch --prune`, so the remote-tracking
refs under `origin/` match what the remote has, including branches the remote
deleted; no file of the checkout or of the host changes. It asks the sandbox
build whether the pi-rukas commit it follows has moved - which builds nothing, as
`build.sh --check` builds nothing, but reports what stops a build from starting at
all: a recipe it cannot cut, or something that is not a plain file at the name of
the copy it stages - and runs `install.sh
--check`, which reports the checkout, the slice, the installed files, any
follow-up an earlier run left undone, and the tests; it merges nothing, installs
nothing, builds nothing and starts nothing. It exits 3 when there is something
to update: a checkout behind, steps left over from an earlier run, files that
differ, or a pi-rukas commit the image is not on. It exits 1 when it found
something an update does not fix: the host's tools, the slice, root's copy of
the command or the tests, even beside something to update. A host whose
`/etc/systemd/system/tehas.slice` is missing or is not the file this version
ships is one of those, and only root can fix it: `tehas update --check` stays
red until `sudo ./bootstrap.sh slice` has been run.

What `install.sh` prints passes through as it printed it, apart from the `next:`
lines this command runs itself. That includes a `Login: NOT CURRENT` report for
`/usr/local/bin/tehas`, the command the other accounts type: root's to install,
so it is named as a line rather than run as a step.

When `install.sh --check` exits 1, `--check` says which kind it found.
`Installed: DRIFT` and `Follow-ups: NOT DONE` are `something to update`.
`Dependencies: NOT OK`, `Slice: MISSING` or `DIFFERS`, `Login: NOT CURRENT`,
`Home: REFUSED`, `Tests: FAILED` and `Cycle token: CANNOT PUSH` are
`something tehas update does not fix`:
running the update
leaves them as they are. A refused home prints `Dependencies:`, `Installed:`
and `Tests:` as `not checked` under it, and nothing else: the script trusts
nothing under a home it cannot prove is tehas's. When `TEHAS_MANAGER_NAME` is
set to something other than 1 to 40 bytes of letters, digits, dot, dash and
underscore, `--check` adds a `Manager: NOT SHOWN` line naming the setting and
the shape it wants; the line is said, not counted, and changes no exit status.

| Exit | Meaning                                                                       |
| ---- | ----------------------------------------------------------------------------- |
| 0    | Updated, or already up to date                                                 |
| 1    | Another update is running, the checkout has local changes, is not on a branch, is not on the default branch of origin or does not know it, cannot fast-forward, has no commit yet, a step failed or ran out of its limit, `install.sh` ran out of its limit or gave no answer, a follow-up install.sh asked for is one this command does not know, systemd did not reload the unit files, a container or unit gave no answer, the record of steps owed exists but cannot be read, or cannot be removed once its last step ran, a status of `install.sh` this command does not know (named in the message), or `--check` found something to update (a checkout behind, files that differ, steps left over from an earlier run) or something an update does not fix (the host's tools, the slice, a host's `/usr/local/bin/tehas` that is not the checkout's, a `TEHAS_HOME` that is not provably tehas's, the tests) |
| 64   | More than one argument, or an argument this command does not know              |
| 69   | install.sh stopped on the carry of the old control issue's pause: a read that failed wrote the host pause flag (fail closed) before any program was copied, or the flag, its marker or the record `state/approval-comments` ([a comment approves no start](/operating#a-comment-approves-no-start)) could not be written, or the load of the settings that this record is made from failed (nothing was installed, no unit was started or restarted, and the next update reads again); an issue that is not there, and a setting that names no issue, are marked and passed over; `--pending` stops with it too until the carry has had its one |
| 75   | `--pending`, behind an adapter upstream, when the ids of the accounts are still owed and no adapter host answered to mint a token through the upstream: nothing was recorded and no follow-up ran; run it again once the adapter host answers |
| 78   | The instance settings are missing or malformed, a login cannot be resolved or its id changed, the adapter host refused the mint through the upstream (`--pending` too, when it records owed ids), git's identity of the bot could not be written or is half set, or there is no platform checkout |

A 69 leaves the host held by the pause flag of `tehas update`, with the
old programs in place: the carry reads the old control issue under the
dispatcher's hold, before the first copy of a program, and fails closed
when the answer cannot be had. The hold owns its flag: a later clean read
takes off only a flag the update still owns, never a pause an operator
asked for, and a `tehas pause` taken over the hold writes a flag of the
operator's own. A hold written by an update from before the flag carried
an owner names nobody: it stands until `tehas resume`, so after updating
an older host, check `tehas status` and resume when the host should work.
The way out is the network or the token,
then `tehas update` again; or skip the read by making the marker of the
carry's once by hand: an empty `$TEHAS_HOME/state/pause-carried` in mode
0600, as the carry writes it. The marker skips the carry for good: before
making it, look at the old control issue for a `tehas:pause` label and run
`tehas pause` first if it has one. Run `tehas status` after updating, and
`tehas resume` after checking when the host should work.

## install.sh

Installs tehas on the host from the platform checkout, for the instance the
host points at. See [The host](/host).

```
cd ~/tehas/platform
./install.sh --check     # change nothing; Home, Instance, Dependencies, Slice, Installed, Login, Follow-ups, Tests
./install.sh
./install.sh --lab-build # a lab host only: programs that read TEHAS_TEST_FEATURES
```

Exit 0 when done or nothing to report, 1 when `--check` found something, a
step failed or another update is still holding the lock after the
`TEHAS_UPDATE_LOCK_WAIT` seconds the run waits for it (10 by default), 78 when
the instance settings or `TEHAS_UPDATE_LOCK_WAIT` are invalid, the
instance's `sandbox.Dockerfile` cannot be read, the home is not provably
tehas's, or `--lab-build` was run from a release tree (nothing was changed).
`--check` reports an unreadable `sandbox.Dockerfile` with an `unreadable:`
line and exits 1.
Any other argument, or these in another order, is refused with exit 64 and a
usage line before anything is built or changed, so a mistyped `--check` never
installs.
`Home: REFUSED` is what `--check` says for the last of those: one line for the
home, the reason under it, and `not checked` for what a home cannot be asked.
`Slice: MISSING` and `Slice: DIFFERS` are something found: `--check` exits 1
until root has run `sudo ./bootstrap.sh slice`, because every sandbox container
runs in the slice and none starts without it. A real run installs either way and
prints a `note:` line instead.

After a real run it prints one `next: <step>` line per follow-up its changed
files call for - the ids the console defines - and starts nothing
itself; `tehas update` is what runs them. Each of those steps is also recorded in
`$TEHAS_HOME/state/update-pending` as the file that calls for it is copied, by the
console this run installs, so a real run needs one that starts before its first
copy: the release tree's, the one it built, or the one installed. A run that dies
partway still leaves its copies owed, and `--check` adds a
`Follow-ups: NOT DONE` line, and exits 1, while any of them is left. It asks
systemd for nothing, but to reload before it removes the earlier layout: a copied unit file is not in effect until systemd has reloaded
it, and that reload belongs to the `units` step, which cannot report a changed unit
as applied when the reload did not happen.

A real run also builds the code index with [tehas index](/tools-dev#tehas-index), once:
when there is none yet and both the sandbox image and the product checkout are
there. Otherwise it prints the command on a `later:` line, which is for a
person and is not a step of `tehas update`; the dispatcher builds the index
when it next starts a cycle with none running. An indexing that fails is a warning and does not
fail the install.

A real run that replaced `versions.env` prints `later: <checkout>/bootstrap.sh
user`. The pins moved, and the tools on the host, pi-rukas among them, follow
them only when that runs; until then `--check` says `Dependencies: NOT OK`. It
is no step of `tehas update`, because it fetches from the network.

**The cycle token.** A real run that ended well then proves that the cycle
token of the adapter's app can push, before the factory starts work on this version. It
asks `tehasbot adapter-token --cycle` for the token and makes a dry-run push with
it from the product checkout (`TEHAS_WORK_REPO`) to its `origin`, to the branch
the sandbox's own push check names. The token reaches git through its
environment, never a command line. It prints `Cycle token:  OK (<login> can push
to origin)`. A refused push, or no token, prints `Cycle token:  CANNOT PUSH`,
the app's login, the faults of a fixed list that git named, such as `returned
error: 403`, or `its own words are not shown`, and what the app needs, and the run
exits 1. A push that ended while another program still held its answer prints
`Cycle token:  NOT PROVEN` with that reason, and the run exits 1 too.
On a [read-only](/operating#read-only) instance the token is made and not
pushed with, since it may not push: `Cycle token:  OK (read-only: <login> may
not push, so no push was asked)`.
What was installed stays installed. A drained factory ends with `the factory
stays drained: ...` in place of the line below; a factory that is not drained
ends with `the factory is not drained: ...`, and the poll's push-fault hold
stops it from starting one issue after another. `install.sh --check`, and so
`tehas update --check`, make the same proof and report the same line, as
something `tehas update` does not fix. A host with no product checkout proves
nothing and prints no line. See
[Troubleshooting](/troubleshooting#tehas-update-says-the-cycle-token-cannot-push).

### Proving a building feature on a lab host

A feature still being built ([features still being
built](/contract#features-still-being-built)) is off in every release: its
switch set to `on` stops every command with 78. A lab host proves one before
it ships, by installing a build that reads `TEHAS_TEST_FEATURES` and naming the
feature there. No release reads the variable, so this is never a setting of a
production host.

1. Make a lab build from a checkout. A release tree has no source and is
   refused with 78:

   ```
   cd ~/tehas/platform
   TEHAS_TEST_FEATURES=work-orders ./install.sh --lab-build
   ```

   Every program is built with `TEHAS_LAB_BUILD=on`, a marker the programs
   read when they are compiled, and gets a lab build's stamp. A lab build reads
   `TEHAS_TEST_FEATURES` and nothing else of the tests: it has no debug
   assertions, so it does not read the tests' other hooks, such as
   `TEHAS_TEST_STORE_ANSWERS`. `TEHAS_TEST_FEATURES` on the command line is
   for this run only: it lets the install see the feature, so a feature with
   programs or units of its own, as plugins have, gets them. The run prints
   `note: a lab build`.

2. Put the variable in the units' environment. The settings load refuses it
   in `instance.env` and `~/.config/tehas/env`. systemd gives every user unit,
   the dispatcher, each cycle and the console they run, the
   variables of `~/.config/environment.d/`:

   ```
   mkdir -p ~/.config/environment.d
   echo 'TEHAS_TEST_FEATURES=work-orders' > ~/.config/environment.d/tehas-lab.conf
   systemctl --user daemon-reload
   systemctl --user try-restart tehas-mcp.service tehas-read.service   # the long-running units that are active
   ```

   Names are separated by spaces. A word that is no building feature is
   ignored.

3. Switch the feature on in `instance.env` (`TEHAS_WORK_ORDERS=on`) and prove
   it. A shell of the tehas user does not read `environment.d`, so a command
   typed there, such as `tehas api --json`, needs the switch in front of it.
   Plugins needs none of this: it has lifted, and `TEHAS_PLUGIN=on` is a
   setting of any host.

Health warns on a lab build whether the variable is set or not. Set, it
names the building features it holds: `A lab build: TEHAS_TEST_FEATURES
names work-orders, still being built. No release reads it.`, where
`work-orders` stands for each building feature the variable names, and
`checks.testFeatures` says `{"read": true, "features":
["work-orders"], "lab": true}`. Unset, it says `A lab build: TEHAS_TEST_FEATURES
is unset, so no building feature is on. ./install.sh without --lab-build goes
back.` and `features` is empty. `tehas status` prints a `features` line either
way.

To go back to a release, switch the feature off, then:

```
rm ~/.config/environment.d/tehas-lab.conf
systemctl --user daemon-reload
tehas update            # or ./install.sh in the checkout
```

Any run without `--lab-build`, from a checkout or a release, installs every
program again: a lab build's stamp matches no other. A run from a checkout
without `--lab-build` builds with `TEHAS_LAB_BUILD=off`, and every run with
`CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=false`, whatever the environment it
runs in says. No build takes rustflags or release profile settings from the
environment (`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`,
`CARGO_TARGET_<triple>_RUSTFLAGS`, `CARGO_PROFILE_RELEASE_*`), and an empty
`CARGO_ENCODED_RUSTFLAGS` outweighs the rustflags of cargo's configuration
files too, so `-C debug-assertions` there does not reach the programs. The
release workflow builds with neither variable set and the same rustflags. `install.sh --check` and
`tehas update --check` report a lab build's programs as `differs`. A run that
finds `~/.config/environment.d/tehas-lab.conf` prints `later: rm ... &&
systemctl --user daemon-reload`, and leaves the file to you. If the variable
stays in the units' environment, health warns on every poll that this build
does not read it.

A real run that ended well on a factory `tehas drain` stopped prints one more
line last: `the factory is drained: tehas limit clear starts the factory, and
this version has run no cycle yet`. A drain has no clock and nothing clears it,
so the version that was just installed has run nothing and is proven only when
`tehas limit clear` runs. The line changes no exit status, and `--check` and
`--pending` print nothing new. The step root owes for the plugin units comes
just before it and before the proof that the cycle token can push:
`tehas update` takes it out of what `install.sh` printed and says it once the
image build and the other follow-ups are done.

It also removes the commands of the earlier layout from `~/tehas/bin`, once
systemd has reloaded the units that name them. See [The host](/host).

**The dispatcher's lock.** A real run holds `state/dispatch.lock` from before
its first copy until the old files are removed, the plugin units have restarted
and the adapter host has answered or 30 seconds have passed, so no poll starts a
cycle or a planning turn in between. A poll holds that lock for its whole run, so the run
waits for it up to `TEHAS_DISPATCH_LOCK_WAIT` seconds: a whole number, 900 by
default, 0 to refuse at once, at most 3600; anything else is the default. It is
read from the environment and asked of the console (`console update wait
dispatch`); a first install from a checkout has no console yet and waits 900. A
poll that holds the lock longer stops the run with exit 1 and `a poll is running
...; nothing was installed`. A home without the marker `.tehas-home` gets it
here once the home is proved tehas's.

**The update from 2.1.** It asks for a drain first. A cycle or a planning turn
that 2.1 started asks for its token in folders this update removes, so while
one holds its lock the run stops with exit 78, before the carry of the old
pause and before the first copy, and names the first one it finds: `#<issue>
still runs: tehas drain --wait 3600, then tehas update; nothing was installed`.
`tehas drain` waits for the cycles alone, so for a planning turn the line is
`the planning of #<issue> still runs: tehas drain, then tehas update once it
ends; nothing was installed`: `tehas status` shows the turn until it has ended.
A lock file that nobody holds stops nothing. A home is 2.1's while it has
`shim/gh` and no `lib/adapter-app.sh`; an update from 2.2 on does not ask. The
update removes `~/tehas/shim` and leaves `~/tehas/bin/gh`: 2.2 installs no `gh`, `env.sh` keeps that one first on `PATH` in the tehas user's shells and units, so `gh` there runs its old pin, which nothing of 2.2 calls ([bootstrap.sh](/bootstrap)),
and a version before 2.2 that `--to` goes back to runs that one through
its shim.

**From v1.4 only.** This release migrates a store that v1.4.0 or a later
release wrote, at schema 23 or newer. Before its first copy, while it holds
the dispatcher's lock, the run asks the store it installs to judge the
database there with a dry run (`store migrate --dry-run --backup
state/backup`). The dry run opens the database to write, so it takes the
store's write lock for a moment, writes the copies the migration would put in
`state/backup` (two when the schema changes, so the disk needs room for two
copies of the database) and removes them. An older store stops the run with
exit 78, the store's line, `... older than v1.4 wrote: update to a v1.4
release first, then to this one`, and `this release cannot migrate ...;
nothing was installed`: no file is copied, the database is left as it was and
no backup of it is written. A backup directory the store refuses, or a copy it
cannot write, stops the run the same way, with exit 78, the store's line and
`this release cannot migrate ...; nothing was installed`: no file is copied
and the database is left as it was. The record files a
tehas before the state store kept under `state/` are no longer imported: a
v0.30 install imported them. A home with no marker `.tehas-home` and other
files in it is refused, as any home that is not tehas's is: every install since
v0.30.0 leaves the marker. Each `state/plan-<n>.json.keep` directory moves to
`$TEHAS_WORK_DIR-plan-<n>.keep` while no planning turn holds its lock; one held
stays, with a `later:` line. See [The state store](/host#the-state-store).

One read says what it cannot read: `store journal-open` answers each open action
with the `args` object it recorded, and with `"args_unreadable": true` and no
`args` for a row whose stored arguments are not a JSON object. Such a row comes
from a store written by hand or from an older release: `journal-record` refuses
an `--args` that is not one. The marker keeps a reader from taking the arguments
of an unreadable action for an action that took none.

One file it reports and never touches: `/usr/local/bin/tehas`, the command an
account that is not the tehas user types, which `sudo ./bootstrap.sh dev` puts
there as root from `host/login/tehas`. Where that setup is in place, its marker
`/etc/tehas/manager` names the tehas user, and a copy of the command that is not
this checkout's makes `--check` add a `Login: NOT CURRENT` line with the commands
that install it (the last ends in `sudo /opt/tehas/bootstrap.sh dev boss`) and exit 1. The
commands name root's own copy of the platform, not the checkout, which the tehas
user can write: see [Root runs its own copy](/bootstrap#root-runs-its-own-copy). A
real run prints the same finding on a `later:` line. It is never a `next:` step,
because no tehas command runs as root, and nothing is recorded as owed. The name
in that command is the marker's; a marker holding something other than an account
name leaves `ACCOUNT_NAME` for the person to fill in. A host where
`bootstrap.sh dev` never ran reports nothing. See [The host](/host).
