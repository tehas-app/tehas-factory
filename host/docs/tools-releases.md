---
title: Releases and polyfills
description: "The tarball, its notes, its pins and the workflow that makes it, and the polyfills of pi-rukas features."
---

# Releases and polyfills

## Releases

A release of tehas is one tarball an adopter can install without git and
without a Rust toolchain. github.com publishes it for each `vX.Y.Z` tag; a person
gets it from the release's list of files.

`scripts/pack-release.sh` makes it, and the release workflow for a tag is a
thin wrapper around the same arguments:

```
TEHAS_PACK_ROOT='<checkout>' scripts/pack-release.sh <tag> <out dir> --console <path> \
  --analytics <path> --mcp <path> --read <path> --store <path> --attach <path> --commit <40 hex> \
  --rukas-commit <40 hex>
```

`--analytics`, `--mcp`, `--read`, `--store` and `--attach` are the other five programs
`install.sh` puts in `libexec`, packed as `libexec/analytics`,
`libexec/tehas-mcp`, `libexec/tehas-read`, `libexec/store` and `libexec/attach`. Each is optional,
and a tarball packed without one has none.
`install.sh` makes and migrates the host's database with the store, so a
tarball without it installs only on a host that has one.

`--forge` is `tehas-forge`, packed as `libexec/tehas-forge`, for the sandbox
image ([tehas-forge](/tools-adapter#tehas-forge)).

`--arch` names the architecture the release is for, `x86_64` (the default) or
`aarch64`, and nothing else is accepted: it is the middle of the tarball's name
and it says which e_machine every program given has to have, so a console built
for the other one is refused before anything is packed. The release workflow
packs `x86_64` only, and the installer and `tehas update` ask for nothing else.

`--commit` is the commit of tehas the tree is, written to a `COMMIT` file. A
tree with no git has no other way to say it, the store records it in the
database, and `install.sh` refuses a tree whose commit it cannot read. It is
optional to the pack script, and the workflow always gives it.

`--rukas-commit` pins the pi-rukas commit the release builds its sandbox from.
`--rukas-digest sha256:<64 hex>` may be given beside it and never without it.
The release workflow gives the commit alone.

The tree it packs is the working directory, or `TEHAS_PACK_ROOT` when that names
one, so a workflow that checks a tag out into its own workspace points the
script at the checkout rather than at the runner's copy of the script. It reads
that tree and its arguments and nothing else: no network, no git. The work is
`xtask pack-release` in the workspace's `console/xtask`
(`console/xtask/src/pack.rs`), which the script builds offline with cargo, or
the build `TEHAS_XTASK` names; the release runner holds cargo already. It
builds no console of its own; the workflow compiles it for linux x86_64 and
hands the binary over. Which
architecture the binaries are is read from the programs themselves, from the
two bytes of e_machine at offset 18 of each ELF header, so a release is not
packed on what whoever ran the workflow believed.

Usage, the list of what is packed and the exit statuses are the script's: run
`scripts/pack-release.sh --help`. Three of them matter to the workflow that calls
this one: a digest without the commit is a bad argument (64), a pin whose value has the wrong
shape is a failure (1), and the two are gated differently; so is a program built
for the other architecture, a failure too (1), since the argument itself is
never wrong. A pin of either shape
is written to `versions.env` in lower case, so a value `git rev-parse` or a
registry gave in upper case is accepted.

What it writes is `tehas-factory-<tag>-linux-<arch>.tar.gz` and
`tehas-<tag>-linux-<arch>.tar.gz`, each with one `.sha256` file beside it,
and it writes none of them before all are ready, so a run that fails leaves
no tarball for the next one to be refused against. A tag older than the
first release under the new name writes the older file and its `.sha256`
alone. The two files are read back after the write and compared entry by
entry, and a difference leaves neither. Unpacked, a tarball
is a single top directory, named for its file, holding what `install.sh` reads: its
`bin/`, `libexec/`, `lib/` and `host/`, the top-level files an install needs,
`instances/example/`, the console as `libexec/console` and the other three
programs when they were given, a `VERSION` file with the tag, a `COMMIT` file
with the commit when it was given, `CHANGELOG.md`,
and `host/versions.env`. `install.sh` run from such a tree has no `console/` to
build from: it installs the programs the release carries as they are, with
`release <sha256>` as the stamp, asks cargo nothing, and keeps the installed
copy of a program the release does not carry. The list is `lib/release.list`, the one place it is written
down, and the gate checks the script and the test against it. An adopter
unpacks it and runs `./install.sh` from inside, as they would from a checkout.
`console/`, the instance directories and the git record are not packed: there
is nothing in the tarball to build from and nothing to check out, and
[The host](/host#configuration-comes-from-git) tells how a checkout installs the
console by building it instead. The `VERSION` file is what makes that install
say which release it is: the version `tehas api`, `tehas version` and the footer of every page
read is the `version.txt` that `install.sh` writes beside the pages, and a tree
with no git has no commit to write, so it writes the tag from `VERSION`.

A tree with a symbolic link under any packed directory is refused: a link is
kept by the copy and followed by `tar`, so its target's content would reach the
release from outside the tree. That is why the tree is a checkout of this
repository and the command makes no other claim about where it came from.

The pins, the last lines of the copy of `versions.env` inside the tarball,
replace rather than repeat a key the tree already carried:

```
PI_RUKAS_FOLLOW=commit:<sha>         the pi-rukas commit the sandbox builds from
PI_RUKAS_IMAGE_DIGEST=sha256:<hex>   upstream's image of that commit, no longer the base
```

The rest of the file is the checkout's own. A checkout follows the pi-rukas
line its `versions.env` names (`PI_RUKAS_FOLLOW=release:3.4`), so an install from
a checkout gets the newest pi-rukas release of that line, every 3.4.Z. A
3.5 or a 4.0 waits for a tehas change. A release pins one
commit, so every install of it gets the same pi-rukas: the one the release
gate built against. `scripts/tag-release.sh` asks `console rukas target` for
the commit the tag's own `PI_RUKAS_FOLLOW` and `PI_RUKAS_REPO` name before the
gate starts and again after it passes, and writes it in the tag's message as
`pi-rukas <sha> <what it is>`. When the answers differ, upstream released
while the gate ran, and nothing is tagged: run it again to gate the new one.
That release has to be published: with its tag alone nothing is tagged, and the
command says to publish it, or to wait, before it starts the gate.
The release workflow reads that line from the tag, logs it and passes the
commit as `--rukas-commit`; a tag without one is not published. It takes the
commit only when a published release of the repository `PI_RUKAS_REPO` names, on
the line `PI_RUKAS_FOLLOW` names, is made of it, no draft and no prerelease, and
asks that repository for its releases and its tags:
without an answer nothing is published. A new
pi-rukas then reaches a host installed from releases with the next release of
tehas. An instance that sets `PI_RUKAS_FOLLOW` in `instance.env` still wins
over the pin, for the sandbox image and for the host's clone that
`bootstrap.sh user` moves.

pi is exact in both: `PI_VERSION` in `versions.env` and the lockfile in
`host/npm/pi/` name one version, and `scripts/tag-release.sh` moves them at a
tag.

### Branches

**A minor of 2.x has one .0 and at most one .1**, never a .2: v2.4.0, v2.4.1, then
v2.5.0. A fix, a security fix too, goes to the branch of the next release, which is
that .1 or the next minor. The tagging command does not hold you to this.

`main` is the line that is released. A vX.Y.0 and its candidates stand on
`main` always. A patch, vX.Y.Z with Z above 0, may stand on its minor's branch
from the day the first final of that minor is published, whatever `main` holds:
v2.3.1 on `v2.3`. Such a patch holds the last published final of its minor,
v2.3.0 in v2.3.1 and v2.3.1 in v2.3.2, and
`scripts/tag-release.sh --patch --branch v2.3` tags it. Its alphas and betas
stand there too, with `--pre beta` beside the rest, and are numbered after the
last final of their own minor, also when v2.4.0 is out. Any other tag holds the
final before it by its number: v2.3.2 on `main`, and every tag of 2.4, hold
v2.3.1. No tag stands on a
commit that holds a tag of a later minor than its own, at whatever stage, on
`main` or on a branch. The release workflow and the tagging command refuse any
other, and one table of cases holds both to the same answer. So the work of 2.4
is merged into `main` after v2.3.0 is tagged there: until then its alphas and
betas stand on `v2.4`. While a prerelease of 2.3 is
out and v2.3.0 is not, the tagging command makes no tag of 2.4 on `main`, and
names `v2.4`. A minor that is given up after a prerelease keeps its number: the
next release of `main` takes it, `--version v2.3.0`, whatever was planned as 2.4.

The branch of a minor is merged into `main`, never squashed. A squash brings the
work without the tags, and `main` no longer says that it holds that minor. The
tagging command looks at the files too: a commit with `api/surface-2.4.txt`, the
frozen names of 2.4, gets no tag of 2.3: patches of 2.3 then stand on `v2.3`. The
release workflow asks a tag that is made by hand the same questions about its
place. It does not ask whether the number is the next one: a run may wait while
a later number is tagged.

At least one final of the minor is published before a patch is tagged on its
branch, and the patch holds the last published one. A tag whose release was
stopped keeps its number and holds nothing up: the next patch is one higher.
Before the first patch, merge the tag of the .0 into the branch, not `main`:
`git merge v2.3.0` on `v2.3`. Publish the .0 before `main` takes in the next
minor: a minor with no published final gets no patch, and once `main` holds the
later one, no final either. Its fixes then go out in the later minor.

A branch that took in a later minor gets no tag of its own any more. Make it
again from its last tag before that merge, and bring over the commits that are
its own. That moves the branch back, which its protection refuses: the owner of
the repository allows it for this one push, and puts the protection back.

After a patch on its branch, merge its tag into `main`, which needs its cures
too: `git merge v2.3.1`. The tagging command says so when it has made the tag.
Merge the tag of a patch whose release was stopped as well: the branch may not
hold it, and then merging the branch does not help. While that patch is the
newest final, `main` gets no tag before it holds it. When a later minor has a
final already, the command goes on and names the patch that `main` lacks.
Tag no patch of an older minor while a release of a later one waits for its
approval: the waiting one would lack it, and is refused.

An alpha or a beta of the next minor may also be cut from the branch
where that minor is made, named for it, `v2.3` for 2.3 (2.2 alone is made on a
branch of another name, `v22_riphub`): the workflow takes an alpha or a beta
whose commit is on that branch, and `scripts/tag-release.sh --version v2.3.0
--pre alpha --branch v2.3` tags its head. While an earlier minor has a
prerelease and no final, that commit is one that `main` does not hold. Before
its first alpha a minor may have pre-alphas, `v2.3.0-alpha.0.1`: a git tag alone,
which starts no release.
Between minor releases two branches are open:

- `main` takes the fixes for the one patch of the current minor
  (`scripts/tag-release.sh --patch`: v2.4.1). Once that is out, a fix goes to the
  branch of the next minor.
- `release/vX.Y.Z` (`release/v1.1.0`) takes the work of the next minor
  release. Pull requests for it go into that branch, and the `verify` gate
  runs on them and on every push to it, as on `main`.

A fix for the patch that the next minor needs too lands on `main` first. After the
patch release, and whenever the next minor needs what `main` has, `main` is merged
into the release branch: merged, not rebased, and never the other way before
the release. Fixes then move one way and nothing is cherry-picked. Changelog
fragments follow: a patch release collects its own on `main`, and the merge
carries that to the release branch; the next minor's wait there.

The next minor lands with a last merge of `main` into its branch, one pull
request of the branch into `main`, merged with a merge commit and not squashed,
and `scripts/tag-release.sh --minor`. Its
alphas and betas may be tagged from its own branch before that, with
`--branch`, once the newest final has been merged into it; its release
candidates and its final are tagged from `main`, so the pull request lands
before the first candidate. From the first tag of the new minor that `main`
holds on, an alpha too, patches to the old line are tagged on its own branch
alone.

`--version vX.Y.Z` names the release instead of raising a part, so a
release can skip a version: from v1.2.0, `--version v1.4.0` tags v1.4.0,
and with `--pre beta` v1.4.0-beta.1. It must come after the newest release.

A factory works on one branch, `main` unless `TEHAS_BRANCH` names another,
so a host that builds the next minor sets `TEHAS_BRANCH=release/vX.Y.Z`.

### Verifying a download

The `.sha256` beside the tarball is in the format `sha256sum -c` reads, and
names the tarball alone, so the check runs in the directory the two files are
in:

```
sha256sum -c tehas-v0.7.6-linux-x86_64.tar.gz.sha256
```

The public key for a signature is `host/release/minisign.pub`, and its
fingerprint is `FE1F47199BDF1A8A`, named in the key's own first line. It is not
the tarball that holds the copy to check with: whoever packs the release signs
it, and a key that arrives inside the download it authenticates is the
attacker's, not the project's. `tehas update` checks with the copy built into
the console it runs, never a file on the host. By hand, the key is read from
the repository, or from `~/tehas/release/minisign.pub`, where `install.sh`
puts it, and compared with that fingerprint before `minisign` is asked
anything:

```
minisign -Vm tehas-v0.7.6-linux-x86_64.tar.gz -p ~/tehas/release/minisign.pub
```

The release workflow signs the tarball, which carries every file of the
release, and checks the signature with the key in the tagged tree before it
uploads anything. The
`sha256sum -c` above proves only that the file is the one published beside that
hash: a download and its hash arrive together, so a check that passes on a
tampered pair says nothing about where they came from. The signature is the
check that does.

### Release notes and the Adopter action

`CHANGELOG.md` at the top of the repository has one section per release,
newest first: `## vX.Y.Z (YYYY-MM-DD)`, then `### Changes` and
`### Adopter action`, the steps an adopter takes after updating: settings added
or renamed, root steps, anything by hand. "None." is a valid action. Work in
progress goes under `## Unreleased`. Before a release is tagged,
`scripts/tag-release.sh` renames it to the release's version in a pull request
and puts a new, empty `## Unreleased` above it.

`scripts/tag-release.sh` reads `CHANGELOG.md` from the commit it is about to
tag, `--dry-run` too, and refuses with exit 1 when the section for the new tag,
or else `Unreleased`, has no `### Adopter action` heading with a line under it,
or no `### Changes` heading with a line under it. It edits the file only to
collect the fragments, to name the release's section and to name the moves of
the pinned tools, below.

`scripts/release-notes.sh <tag>` prints the text of a release's page, and the
workflow publishes the release with it. A tag with a section of its own gets
that section, without its heading. A release `vX.Y.Z` without one is an error
(exit 1), and the workflow publishes nothing: it never takes `Unreleased` in
its place, since that section holds every change since the last release. A
prerelease without a section of its own gets what is new since the tag before
it: a first line `New since <tag>.`, then the items of `Unreleased` at the
prerelease's tag that `Unreleased` at the tag before did not have, under their
headings, with "None." under an Adopter action that has nothing new. An item
is a bullet with its continuation lines, or a paragraph under
`### Adopter action`. The tag before is the highest release or prerelease tag,
lower than this one, that its commit reaches. Both versions of the file are
read with git, so the tags must be in the checkout; when the tag before has no
`Unreleased` section the script fails rather than print the whole section. The
rules are `xtask release-notes` (`console/xtask/src/notes.rs`), which the
script runs.

The page of a tag is short: at most 12,000 bytes. A longer one, of a prerelease
or of a release, is its Adopter action, whole and word for word, its known issues
when they fit beside it, and a line with the link to `CHANGELOG.md` at the tag,
which has the full notes. When the known issues do not fit, that line says that
they are there. An action is never cut: one that is longer by itself is on the
page, and the script says its size on stderr. `Unreleased` is always printed whole.
Both scripts refuse a section with another heading that has "adopter" in it, such
as `#### Adopter actions`, and name the line.

`scripts/tag-release.sh` makes the same page before it tags and weighs it, not
the whole section. It refuses one over 125,000 bytes as it is sent, the most
that github.com takes. It says the size of one that its Adopter action alone
takes over 12,000 bytes, and goes on.

A pull request does not edit `CHANGELOG.md`, so two open ones do not conflict
there. It adds a fragment, `changelog.d/<issue>.md`, with a `### Changes` and
an `### Adopter action` section, either of which may be left out; text outside
them is refused. An Adopter action of only "None." is collected only when the
section and the other fragments have no action, so a page never ends real
steps with "None.". A pull request with no issue names the file after its branch,
each `/` a `-`: branch `fix/typo` writes `changelog.d/fix-typo.md`, and
`scripts/collect-changelog.sh --name <branch>` prints that path. A line inside
a fenced code block is text, so a `#` comment there is not read as a heading;
a line in one that starts `## ` or `### ` is refused, since it would read as a
heading of `CHANGELOG.md` once collected, and so is a block left open.
`scripts/release-notes.sh Unreleased` prints the Unreleased section with the
fragments' lines added under their headings, ordered by issue number. A tagged
release is read from `CHANGELOG.md` alone.

`scripts/tag-release.sh` counts the fragments' Adopter action, and `--dry-run`
prints the section with the fragments collected. When the head has fragments,
the head's own `scripts/collect-changelog.sh` (the version in the commit being
tagged, not the operator's checkout) moves their lines into the release's
section and deletes them. For a release `vX.Y.Z` whose head has no
`## vX.Y.Z` section, the same pull request renames `## Unreleased`, with the
fragments in it, to `## vX.Y.Z (YYYY-MM-DD)`, the date of the run in UTC, and
puts a new, empty `## Unreleased` above it; it is opened even with no
fragments. A prerelease keeps its fragments under `Unreleased`, which keeps its
name. Then it runs the gate, opens a pull request from `changelog-<tag>`, and
tags nothing; the tag, and the move of the pinned tools, wait for a person to
merge it. An open pull request from such a branch holds the tag. A head with
fragments and no `scripts/collect-changelog.sh` is not tagged. A prerelease
whose tag before has no `Unreleased` section is not tagged either: its notes
could not be made. `scripts/collect-changelog.sh --print` shows the result without
changing a file. The rules are `xtask collect-changelog`
(`console/xtask/src/changelog.rs`), which the script runs.

A host moving from its platform checkout has no version installed, so its notes
start at the newest `vX.Y.Z` tag at or before the checkout's HEAD, which
`tehas update` reads with `git describe` from what the repository already has;
with no such tag it is shown every release.

#### The list of all releases

A host reads the list of all published releases, with their pages.
`scripts/tag-release.sh` keeps at least 50,000 bytes of that list free: it counts
the list with the new page on it, in a dry run too, and refuses a tag that leaves
less. It also refuses when it cannot read the list. To make room, shorten the
pages of old releases on github.com: their full notes stay in `CHANGELOG.md`. The
manager of the release may allow one tag to go on:
`--over-list "<who allows it, and why>"`. The command says so, and the message of
the tag keeps it, with the bytes that were free.

The count is made before the tag. A page that is published or made longer by
hand after that is not seen: look at the count of the next dry run.

### Pinned tools move with the release

Every tool in `host/versions.env` and in the npm trees beside it
(`host/npm/`, `host/sandbox/npm/`) is pinned to an exact version, and
`bootstrap.sh` installs only what the file says. `scripts/tag-release.sh`
moves the pins before it tags, through `scripts/pins.sh move` (`console pins`):
each to the newest release of the major version it has, taken from the tool's
own source: nodejs.org, github.com releases (bun, shellcheck, jq, Rust,
codebase-memory-mcp, OSV-Scanner) or tags (rustup), npm (the npm trees, and
tsc), crates.io (vipune, oo) and Docker Hub (Caddy). Each version moves with what the header of `versions.env` pairs
with it: the publisher's checksum or the hash of the download, the lockfile
of an npm tree (npm locks it again; a version younger than npm's
`min-release-age` is not taken) and its `_LOCK_SHA256`, Caddy's digest in the
three files that name it, and vipune's model at the revision the new vipune
asks for, with its two hashes from Hugging Face. tsc, `TSC_VERSION`, moves with
the sha256 of npm's tarball of it, which must match the sha512 integrity the
registry publishes. The kit's type check reads the version from `versions.env`. pi, `PI_VERSION` and the tree
in `host/npm/pi/`, moves with them, so a release names one pi. The script
leaves pi-rukas's line alone: the release workflow pins its commit when it
packs (see above). OSV-Scanner is the one pin `bootstrap.sh` does not install: the gate
of `verify.yml` downloads it into the runner's own temporary directory.

The kit's Solid moves too: `PINS` in `tools/vendor-solid/src/main.rs`
(solid-js, @solidjs/signals, @solidjs/web and @solidjs/html), each to the
newest release of its major on npm, with the tarball and sha512 integrity
the registry gives for it, under the same `min-release-age`. A release whose
peer dependencies or dependencies on another of the four are not met by what
that one moves to is not taken, and neither is a release that a pin which
stays does not accept. The pin stays at the version it has, and the script
prints `kept <package> <version>: <why>`; the pull request below lists those
lines apart from the moves. When a Solid pin moved, the script runs
`tools/vendor-solid`, which rebuilds `host/fun/kit/vendor/solid.js`, its
`LICENSES` and the kit's `MANIFEST`. It does not change `vendor/solid.d.ts`
or the `library solid` line of `host/fun/pages.max`. When the new bundle
breaks the gate, the gate the script runs before it pushes fails: the release
stops with 1, and no branch is pushed and no pull request opened. A person
then moves Solid by hand, or tags with `--no-pins`. See
[Upgrading Solid](/frontend#upgrading-solid).

Under 0.x a minor release can break, so "same major" moves vipune from 0.15 to
0.20. A later major version is never taken. The release's section of
`CHANGELOG.md` names each move under `### Changes` and each major held back
under `### Held back`, for a person to decide.

When anything moved, the script runs the gate there, pushes a branch
`pins-<tag>`, opens a pull request and exits 2 without tagging: verify.yml runs
on that commit, a person merges it, and the next run tags. While such a pull
request is open the script names it and exits 2. A source that cannot be read,
or a move that fails, stops the release with 1, before any factory installs the
tool. `--no-pins` tags without moving them. `scripts/pins.sh check` prints each
pin and what it would move to, and changes nothing. A factory takes the new
tools when its tag moves, on its next `bootstrap.sh user`.

### The release workflow

Before a tag, look what runs and what waits on GitHub's own machines: it runs a
fixed number of them for the organisation at once, and a job past that number
waits, a release's too. Ask in each repository of the organisation:

```
gh run list --status in_progress
gh run list --status queued
```

The nightly `fuzz` run may be put off: `gh run cancel <id>`, and after the
release `gh workflow run fuzz.yml`. It publishes nothing and holds no tag back.
It takes 8 machines at a time. Its schedule names a time of the night, and
GitHub may start it hours later. Let a `release-gate` or a `release` run go on.

`.github/workflows/release.yml` runs on the push of a `vX.Y.Z` tag, or of a
prerelease tag (below), on clean
GitHub-hosted runners (`ubuntu-24.04`), not on the organisation's own runners
that pull requests run on. The job `build` builds and packs, the job `try`
starts what was packed, and the job
`release` signs and publishes, each on a machine of its own. The build job
installs what it builds with: jq and rustup at the versions and
hashes `host/versions.env` pins (each download tried again when its transfer
fails, and checked against its hash), and Rust at its `RUST_VERSION` with the musl
target, and musl-tools with apt: the static MCP server reaches wasmtime, whose
build compiles C, so the musl build needs `musl-gcc`. The first step's jq is
the image's. Before it runs anything of the
tagged tree it checks that the tagged commit is on the default branch `main`,
or, for an alpha, a beta or a patch, on the branch its minor is made on, and that the account that pushed the tag is an admin of the repository, not a
bot; a tag that fails either check publishes nothing. It builds the console, the
analytics program, the store, the attachment checker, `tehas-dispatch`,
`tehas-cycle`, and the MCP
server and `tehas-forge` (both static, musl) with `cargo build --release --locked`, all through
`scripts/build-programs.sh`, the build the release gate's job `build` also runs
on the same kind of runner, so a commit the gate passed is one the release can
build. It resolves the pins, runs
the pack command above (which refuses any program whose e_machine is not the
one its `--arch` promises) with the front and the plugin engine
`api/engine/pin` names ("The plugin engine", below), and writes the notes of
the release. It has no secret and only reads the repository. It hands the two
tarballs and the notes to the release job as an artifact kept for a week, and
the hash of each as an output of its own.

The job `try` takes the two tarballs as the release job does, by the build's
hashes, unpacks each into an empty folder and starts every program of it once,
with nothing of the build's machine beside it. `tehas --version` says the
release and the commit, `oo` its own pinned version, and `tehas-forge` says
"release not known", for only the sandbox image tells it its release. The other
programs name no version and are asked how they are used. A program that is
missing, does not start, says something else or gives no answer in a minute stops
the run before anyone is asked to approve it, and so does a file that can be
started and is neither one of the build's programs nor a script of the tagged
commit. Each program script in the packages has the text of the tagged commit, or
the run stops. A package holds files and folders alone, with plain names: a link
or an odd name stops the run too. The scripts, and what the kit holds, are not started. The job has no
secret, no environment and a token with no rights, and hands nothing on. It sets
nothing up: `tehas setup` with a new release stays a trial by hand.

The release job builds nothing and runs no program of the tree or of the
build. It checks the tag and who pushed it once more, stops when a release of
the tag is published already, takes the three files only when they are the ones
the build gave the hashes of, and writes each `.sha256` itself. With minisign at
a pinned version and hash it signs each tarball by its exact name, checks each
signature against
`host/release/minisign.pub`, and publishes the release with six files for
each architecture: the two tarballs, each with its `.sha256` and its
`.minisig`. Nothing else is published beside them. Releases publish these six
since 2.2. Under its top folder a tarball carries, beside the programs:

| Path | What it is |
| --- | --- |
| `host/release/install` | the installer ("The installer", below) |
| `libexec/front/tehas-front` | the front of a machine with no factory, static, which a part of the family installs as tehas where no tehas is; `install.sh` does not install it |
| `api/plugins-default`, `api/plugins-blessed` | the release's default vetted entries and its blessed list, which a chain run reads from a release alone |
| `api/requires.json` | the lowest industry that may install the release, which an industry reads before it drains a factory ([The industry a release needs](#the-industry-a-release-needs)); from 2.4 on, in a prerelease too |
| `libexec/engine/engine.wasm`, `libexec/engine/engine.wasm.wit` | the plugin engine and its WIT listing, as `api/engine/pin` names them |
| `libexec/tools/vipune`, `libexec/tools/oo` | vipune and oo, built once by the sandbox base's stage `cargo-tools-out`: the base image and `bootstrap.sh` take them instead of compiling them on each host, and compile them when they are missing or do not start |
| `libexec/adapter/adapter.wasm` | the adapter's component, as `api/adapter/component.pin` names it |
| `libexec/adapter/dist/routes.json`, `libexec/adapter/dist/operations.json` | the adapter's route table and its persisted operations, which the host reads beside the component; the pack carries all three from the one checked plugin package and refuses a table whose hash is not the `routes_sha256` of the default entry of the pinned component |
| `libexec/adapter/kit/` | the release's kit, when the pinned component's package carries one: `kit.json` and the `bin/` of the programs it names, which the pack stages as 644 beside the component and holds to the `kit_sha256` the default entry of the pinned component names; `install.sh` holds the folder to that entry before its first write, installs the kit.json as 644 and each program as 755 in the names of its own table, and sweeps the home's folder when the entry names none |

Before it builds, the workflow compares the public names in `api/` (the
commands, flags, settings, fields and schemas) with those of the release
before: the nearest older published release of the same `X.Y`. A draft does not
count, nor does a tag whose run was stopped, so the next tag still answers for
the names a stopped one lost. The first release of an `X.Y` has none before
it. It is compared with the last published final of the minor before: the run
names every public name that is gone since then, one that moved to
`api/frozen-2.x.txt` and one that was taken off that list or off
`api/surface-X.Y.txt` too, and stops when the tag's section of `CHANGELOG.md`
(`Unreleased` for a prerelease) does not say it. A line says it when it has the
name in backquotes as a person types it: `` `tehas top` ``, `` `TEHAS_NAME` ``,
or for one flag the command and the flag. The flags of a command that goes need
no line of their own. What the line says of the name is not read: that is for
the reviewer. A `vX.Y.0` and its prereleases may add names; a patch may not.
A removed name, or any changed one, stops the run before anything is
published, a bound that only became wider too. The run's summary lists every
difference and marks each one that stopped it. A list of releases that cannot
be read stops the run as well, and no input or setting skips the comparison.

After a red run a person decides. A name that went by mistake is put back, and
the next number is tagged. A break that is wanted needs a reviewed change of
the check itself, in the workflow or in `console/xtask/src/api_changes.rs`, in
the commit that is tagged, and a new tag. A published release is never
withdrawn or made a draft for it.

`cargo xtask api-changes <tag>` compares by hand in a checkout that has the
tags: with the nearest older tag, as its first line says, or with
`--published <file>`, the published names one a line, as the workflow does.

The signature of a package covers every file of it, and its comment names
the file it signs. The two packages hold the same files: the pack reads the
two written files back and compares them entry by entry before either is
signed, so a release never signs two packages that disagree. A package holds
files and directories only, under one top directory, so `tehas update` and
the installer of every release since 2.0 take it. Releases up to v2.1.0-beta.2
also published `install`, the front and the plugin lists as files of their
own, each signed; those releases keep them.

The adapter's component is read by a job of its own: the job that
downloads the adapter plugin's released asset, checks its hash and
unpacks it holds only read access to the repository and waits in no
approval queue, and hands the component to the build job as an
artifact kept for a week, with one hash over all its files as an
output. The build job checks the files against that hash and the
component against the pin's component hash before the pack, and the
pack checks it again.

The first job, `gate`, asks GitHub for a green run of the release gate on the
tagged commit, with the proofs for a release candidate and a final, that ran the
commit's own `release-gate.yml`. Without one,
or when the runs or their file cannot be read, nothing is built
([How a release is gated and tagged](/operating#how-a-release-is-gated-and-tagged)).
It holds the right to read the runs, no other job does, and it has no checkout:
it compares the file by its hash.

Each job with a checkout checks that it works on the tagged commit, and the
release job asks GitHub for the tag's commit again before it publishes. When the
tag names another commit by then, a draft can be left, and the run says what to
do with it. A run that is started again makes a draft of its own and does not
speak of the first one: delete that one on the page of releases before.

The release is made as a draft and published only when every file is on it.
Everything is fetched, checked and packed before then, and nothing is added
to a release after it is published: a bad release is followed by a new
version.

A final is marked as the latest release only when no published final has a
higher version: v2.3.1 after v2.4.0 is published and v2.4.0 stays the latest,
the one `host/release/get` fetches. The run looks before it makes the draft and
again before it publishes it. When the published releases cannot be read, it
stops, and the second time it says what to do with the draft: its own draft is
on that list, so an empty one is no answer. The release jobs of all tags run one
after the other, and none is cancelled for another, so two finals that come close
together each see the one before. A release job that waits for a person may hold
the next one back: approve or reject it. A tag runs the `release.yml` of its own
commit, so this holds for the tags whose commit has it. For a patch of an older
minor without it, approve one release after the other is published, and look at
the mark. When it is on the wrong release, a maintainer sets it by hand on the
final of the highest version: `gh release edit v2.4.0 --latest`. A run keeps its
built packages for 7 days, the wait behind another release included; after that
the whole run is needed again.

The signing key is the secret `MINISIGN_SECRET_KEY` of the repository's
environment `release`, the whole secret key file, and its password, if it has
one, is `MINISIGN_PASSWORD`. The environment takes only tags and waits for a
required reviewer, so the release job signs only after a person approves its run
under "Review deployments". The approval is asked for after the build and the
job `try`, when the packages are made and have started. The notes on a release's page are under no signature: a
signature covers a package alone. A tag runs the `release.yml` of its own commit:
approve only a tag you expect, on main or on its minor's branch, whose run shows
the five jobs `gate`, `component`, `build`, `try` and `release`. Read the notes before you
approve, above all their commands and links: they are `release-notes.md` in the
artifact `release-packages`, at the foot of the run's page.
The repository holds no copy of the key outside that environment.
`SECURITY.md` says how to report a vulnerability. A run that
cannot sign, or whose signature the key in the tree does not check, publishes
nothing.

### The plugin engine

The engine plugins run in is StarlingMonkey through componentize-js, and its
builds are not reproducible, so it is built once and carried, never rebuilt.
`api/engine/pin` names it: the release of tehas that carries it, the commit
it was built from, the sha256 of its component and the sha256 of its `.wit`.

Each release of tehas from v2.1.0-beta.3 carries the engine the pin names
inside its tarball. The release workflow downloads
`tehas-engine-<sha256>.wasm` and `tehas-engine-<sha256>.wit` from the
release the pin names, over its public URL and with no credentials, and
checks each against the pin's sha256 before the pack takes it. The pack
checks both again against `api/engine/pin` in the tagged tree and puts them
at `libexec/engine/engine.wasm` and `libexec/engine/engine.wasm.wit`, under
the tarball's one signature. The names are fixed; the sha256 is in the pin
alone. A pin that is malformed, that names the release being made, or whose
files do not match stops the release before anything is published. The
release only carries the engine: nothing in tehas installs or loads it yet.

v2.1.0-beta.2 is the one published copy of the engine the pin names now, as
files of their own beside its tarball. The separate engine prerelease no
longer exists. The engine was built by
`.github/workflows/engine.yml` for the tag `engine-componentize-js-0.23.0`,
at the commit the pin names; the tag and the commit are the build's
provenance, not a place to fetch the engine from. v2.1.0-beta.2 and its three
engine assets are never deleted while `api/engine/pin` on any supported branch
names it.

`.github/workflows/engine.yml` builds the engine for the `engine` world of
`api/engine/engine.wit`, which stands in the plugin world's place: the engine
keeps the driver forwarding to whichever plugin's JavaScript it loaded, and
answers `tehas:engine/parse` itself, the operator's parse of one file's text
that names the imports the source writes, or names the dynamic `import` it
cannot name with its position, or says its syntax error with its position,
and runs none of the source. The parse answers only on a fresh engine: once a
script has been loaded it refuses, so the operator instantiates one engine
per vetting. The parser, the npm package acorn (MIT), is bundled into the
engine's bootstrap at the version the tree pins. The build runs on the npm
tree `tools/engine/`, removes standard input and output with WASI-Virt, and
refuses an engine that imports anything but the plugin world, `wasi:random`,
`wasi:clocks` and `wasi:io/poll`, or that does not export exactly the plugin
world's driver, jco's script-loader and one parse of the shape
`api/engine/engine.wit` gives (`cargo xtask engine-check`). A pull request
that changes what the engine is built from builds it, checks it, and
publishes nothing.

The provenance that exists today is only what the former tag run of
`.github/workflows/engine.yml` made, for the tag `engine-componentize-js-0.23.0`.
The workflow now builds and checks pull requests and publishes nothing, and no
workflow can make new attested bytes until tehas-app/tehas-factory#4734 lands a
publish path: moving the pin today can only name an engine release that is
already published, and the command below verifies the bytes that run made.

Whoever moves the pin checks the engine's provenance first, with the whole
command and the build tag and commit its provenance names:

```
gh attestation verify tehas-engine-<sha256>.wasm --repo tehas-app/tehas-factory \
  --signer-workflow tehas-app/tehas-factory/.github/workflows/engine.yml \
  --source-ref refs/tags/<tag> --source-digest <commit> \
  --deny-self-hosted-runners
```

and the same for the `.wit`. With `--repo` alone it accepts provenance that
any workflow of the repository made on any ref. A saved attestation bundle
verifies offline: add `--bundle <file>`. They then check that the release the
pin names lists the component and its `.wit` with the pinned sha256s. The
sha256 on a release page is only as good as that page: the operator trusts
the engine through the sha256 it pins, which a reviewed change sets. A change
to the engine's WIT moves `wit_sha256` in its own change and leaves the pin
naming an older engine until the pin moves. The operator reads no pin yet;
once it loads the engine, it checks it by its sha256 and its imports, never
by `wit_sha256` alone.

### Prereleases

A prerelease is a release of a version before it is final: `vX.Y.Z-alpha.N`,
then `vX.Y.Z-beta.N`, then `vX.Y.Z-rc.N`, then `vX.Y.Z`. The release workflow
builds, signs and publishes a prerelease tag from its one commit exactly as it
does a release, and marks it a prerelease on github.com, never the latest release.
Its notes are its own section of `CHANGELOG.md`, or else what is new under
`Unreleased` since the tag before it
([Release notes](#release-notes-and-the-adopter-action)).

A prerelease may ship a prerelease of the adapter's plugin, a final may not:
`scripts/tag-release.sh` refuses a final, a patch too and in a dry run too, while
`api/adapter/component.pin` or `api/plugins-default` of the commit names a plugin
release that is not a final. Publish the plugin's final and name it in both first.

`scripts/tag-release.sh --pre <alpha|beta|rc>` tags the next prerelease of the
version `--patch`, `--minor` or `--major` names: from `v0.30.7`,
`--major --pre alpha` tags `v1.0.0-alpha.1`, and the next run on a newer head
`v1.0.0-alpha.2`. A stage does not go back: once a beta of a version is out, it
refuses an alpha of it. A head that already carries the newest prerelease of
that stage is left as it is. The next version is still counted from the newest
release, never from a prerelease, and the rest of the run (the changelog
checks, the fragments, the polyfills, the pins and the release gate) is the
same as for a release.

A patch, vX.Y.Z with Z above 0, needs no candidate. A large one is tried on its
signed beta first: `scripts/tag-release.sh --patch --pre beta --branch v2.3`
tags it, and the run below is on that beta. For a small one the release gate
and the job `try`, which starts every program of the built packages before
anyone is asked to approve them, are enough, and its final is tagged at once.

A release candidate and a final of a vX.Y.0, and the final of a large patch,
take one more step before the tag, checked by hand: a green run of the whole
chain in tehas-app/tehas-e2e, a private repository of the maintainers. That run installs signed releases only, so
for a candidate the run that counts is on the last signed prerelease before
it, whose tree differs from the candidate's only by the version words,
`CHANGELOG.md` and the pinned tools that move with the release; before the
final of a vX.Y.0 the run is repeated on the signed candidate. On the main of
tehas-app/tehas-e2e, `manifest.toml` names that release as `tag` under
`[tehas]` and as `factory` under `[set]`, and has a `[[plugin]]` row for
each entry of the release's `api/plugins-default`, under the same name: the
row's `commit` is the entry's commit, and its `sha256` is the `asset-sha256`
of the release's `api/adapter/component.pin`. The run of that set is green
when it ends with one evidence line for each plugin,
`evidence: chain step 13: factory <tag> industry <tag> obeya <tag> plugin <name> <tag> <sha256>`,
naming that set, and skips no other step: the only steps it may skip, each
on a line `evidence: chain step <n>: skipped: <reason>`, are 0, 4, 5 and 12.
The chain runs by hand on a host today, so its evidence lines are in the
tehas-e2e pull request that moved the manifest to that set, and a releaser
reads them there. A candidate or a final that needs those lines is not tagged
without them.

`tehas update` passes over prereleases: a host installs one only when it is
named, `tehas update --to v1.0.0-alpha.1`. A host on a prerelease stays on it
through a plain `tehas update` until a newer release is out.

### The industry a release needs

`api/requires.json` names the lowest release of industry that may install the
package: `{"api": 1, "industry": "v2.4.0"}`, under
`api/requires.schema.json`. An older industry installs nothing and names that
version. `scripts/tag-release.sh`, in a dry run too, and the release workflow
before it builds refuse a release of 2.4 or later when

- the file is missing or does not read;
- it names an industry of another X.Y than the release's own;
- the release is a final and it names a prerelease;
- the release is a patch and it names a lower one than vX.Y.0 did.

Versions are ordered as releases are: `alpha.2` before `alpha.10`, and every
prerelease before its final.

**Who prepares a vX.Y.0 sets the file to vX.Y.0**, in the pull request that
prepares it. Its prereleases keep the first prerelease of industry that they
work with: the file says `v2.4.0-alpha.1` until v2.4.0 is prepared, and v2.4.0
is refused while it does. The first pull request of a new minor sets it to the
first prerelease of that minor. A patch leaves it as it is, unless an industry
has to be upgraded before a factory takes the patch: then it names that
industry. No check asks whether the industry it names exists: look at the number
twice.

### What a patch may not change

From 2.4 on an industry takes a factory to a later patch of the minor that it
carries, without a patch of its own. So a patch changes nothing that such an
industry relies on. `console/xtask/relied-on.json` lists it, besides the public
names and the schemas: the systemd units, the exit statuses, the parts and
options of `bootstrap.sh` and `install.sh`, the headers between the adapter
host and a gateway, the required settings, the columns of `host/labels.tsv`,
what the package holds, where things stand on a machine, the markers of
`host/markers.tsv`, the names that a factory and a cycle's work go by, the major
of pi-rukas that it follows, the versions of the two stores' schemas and the
public signing key. So are the arguments of `host/release/install`, the files and
the signature beside a package, the requests of the adapter host to a gateway with
their scopes, and three logs by their paths. Of the words in a log only one form is
listed, `<time> wait #<n>:` and `<time> skip #<n>:` in `dispatch.log`: an industry
takes these issues out of those that are ready to start. A patch may say all else in
a log in better words.

Three things may change in a patch, and the release's run and the tag command name
them. The plugins' entries in `api/plugins-default` may change, for a plugin can
need a patch ([Withdrawing a plugin version](#withdrawing-a-plugin-version)). The
package may grow, for a fix can need a new program; nothing goes from it. And
pi-rukas may move within its major, from 3.0 to 3.1: whoever prepares the patch then looks whether a cycle still works in `.worktrees/lean-<n>` and still
writes the word `pi-rukas:handoff`, which an industry reads. What belongs to a
feature that is still being built is not in the list; the pull request that
ships the feature brings it in.

A test holds the list to the code in every commit: what the code has no more is
red. For most kinds what the list lacks is red too. Five things are written by
hand, and no test sees one that is missing there: the places on a machine, the
names, the single files that an industry reads out of the package, the programs
that the pack lays below `libexec/`, and the columns of `host/labels.tsv`. Whoever
adds something that an industry is to read there adds it to the list. Until vX.Y.0 a pull request that changes one
of these changes the list with it. From vX.Y.0 on the list is
frozen: `scripts/tag-release.sh`, in a dry run too, and the release workflow
before it builds refuse a patch whose list is not that of vX.Y.0, and name
each entry. **A fix that needs a step of the store's schema, a new required
setting or another of these waits for the next minor.** Whether one cannot wait is
decided by the maintainer who tags finals. Then a reviewed pull request changes the
check itself, in `console/xtask/src/relied.rs`, and sets `api/requires.json` to the
patch of industry that knows the change: an older industry would take a factory to a
release that it does not fit.

### Withdrawing a plugin version

A bad version of the adapter's plugin, the adapter plugin the release pins in
`api/adapter/component.pin`, is withdrawn by the next release of tehas: an alpha
or a beta where one is under way, else the one patch of the minor where it is still
to come, else the next minor.

**Until then** a person does this on each factory:

- The adapter's plugin cannot be taken out, for a factory reaches its code host
  through it. `tehas plugin disable` knows the plugins of `TEHAS_PLUGINS` alone,
  and no setting turns this one off. `tehas pause` keeps new cycles from starting;
  a cycle that runs goes on, and the poll still reads through the plugin.
- Where an earlier release has a good version of the plugin, go back to it:
  `tehas update --to <version>`, or behind an industry
  `sudo industry factory upgrade <project> --tag <version>`. An older release can
  need an older copy of the store
  ([Backups and restore](/operating#backups-and-restore)).
- A plugin that you added yourself is another matter: `tehas plugin disable <name>`
  turns it off at once ([Turn one off](/plugins#turn-one-off)).

The steps of the release:

1. **The plugin.** A fixed release is tagged, or an earlier good release
   that fits the same core is chosen. The bad release stays published:
   `tehas update` first fetches the package of the release that is running,
   so deleting it would stop the update that replaces it. A published
   release cannot be changed, so a fix is always a new version, tagged on
   the plugin's main. It is published before the factory is tagged, since
   the factory's release job downloads it.
2. **The factory.** `api/adapter/component.pin` and `api/plugins-default`
   move together in one pull request, with the release law's constants in
   `console/xtask/src/tag/lane.rs` and a changelog fragment, which says under
   `### Adopter action` where industry goes first (step 5). The first two
   are gate files, approved by a maintainer. Write the new `tag`, `commit`,
   `asset-sha256` and `component-sha256` into `component.pin` by hand. Then
   `cargo xtask adapter-vet --package <tgz> --write` checks the package
   against the two sums, refuses one that is not the package's, and writes
   the entry. It cannot tell a wrong `tag` or `commit`: hold those two to
   the release's provenance. The constants in `lane.rs` are changed by hand.
   Where `--write` cannot be run, make the entry by hand, as below; the
   check of the pull request runs `adapter-vet` on it all the same.
   - **By hand:** download the release. Check its provenance (the plugin's
     release workflow, the tag, the commit), that the commit is on the
     plugin's main, and every file against the package's index. Stop if the
     origins, the grants or the world differ from the vetted entry: a person
     decides. Then write the values and run
     the laws of the pin, the entry, the adapter host and the update.
   - **A second read:** a second person or session works out the values
     again. A change that the tool does not call `same`, a return to an
     earlier plugin and every change made by hand also get a security read.
3. **The checks.** The full release gate, then a green chain run on the
   release's signed prerelease ([Prereleases](#prereleases)): a new plugin is a
   large change.
4. **The tag.** A maintainer cuts that prerelease. The owner tags the final.
5. **Industry.** Its hosts run the plugin that it pins, so it takes the fixed
   one in its own next release: its adapter pin and its vendored tehas move
   together, then it is tagged. It goes first where the release of tehas is a
   prerelease or a later minor than it carries, for it takes no factory there.
   To a patch of the minor that it carries its factories go without waiting, from
   2.4 on, unless one of these holds:
   - The plugin's lists changed: its questions, routes, origins, token shapes or
     the address of git, which are `operations`, `reach`, `origins`,
     `token_shapes` and `git_root` of its entry.
     An industry passes on those that it carries, and takes no factory to a
     patch that has others. `scripts/tag-release.sh`, in a dry run too, and the
     release workflow compare the entry with that of each final of the minor
     before the patch, for an industry can carry any of them: a return to an
     earlier plugin changes the lists too. They name each final that has other
     lists, say so where the entry changed and no list did, and refuse nothing
     for it. `api/plugins-lists.sample.json` shows it case by case, and an
     industry can hold its own comparison to the same file.
   - `api/requires.json` names that patch
     ([The industry a release needs](#the-industry-a-release-needs)).
   - The bad plugin keeps industry from reading releases: it reads those of its
     factories through its own plugin, so it cannot fetch the fixed one.

   An industry of 2.3 always goes first.
6. **The hosts.** Where industry goes first, it is upgraded before its
   factories, and its own upgrade needs no plugin. Otherwise its factories are
   upgraded at once. A factory alone runs `tehas update`, and
   `tehas update --to <version>` for an alpha or a beta, which a plain update
   passes over. On each factory `tehas version` then names the release.
7. **A factory alone whose plugin cannot read releases.** As root, run the
   first install's script for that version, without its bootstrap:
   `curl -fsSL https://raw.githubusercontent.com/tehas-app/tehas-factory/main/host/release/get | sudo sh -s -- --version <fixed> --no-bootstrap <user>`.
   It puts the release in `~<user>/tehas/versions/<fixed>` and points
   `~<user>/tehas/current` at it. Then, as the user, run
   `~/tehas/current/install.sh`: until it has run, the bad plugin stays in use.
   Then run a plain `tehas update` once more. It does what `install.sh` named
   under `next:`, the MCP server's unit and the work image, and until it has
   ended well no cycle starts. `tehas update --check` then ends with 0.

Run a plain `tehas update` before step 7: where only the installed component is
damaged, the adapter is held too, `tehas update --check` names the file as drift,
and the update puts it back from the release on the host. Step 7 is for a plugin
that is bad as released.

With the adapter held, `tehas update` can still read releases while the
factory has a token that it kept, which lasts an hour at the most. Without one it
ends with 78, says why and switches nothing: then take step 7. Behind an industry
the update reads releases without the factory's plugin, so it still names the
drift there, and step 7 is the way back too.

### The installer

`host/release/get` is the first install of a host, a POSIX shell script
served from the repository and run as root:

```
curl -fsSL https://raw.githubusercontent.com/tehas-app/tehas-factory/main/host/release/get | sudo sh -s -- boss
```

From v2.1.0-beta.3 a release publishes its tarballs, their `.sha256` files
and their `.minisig` files only: the installer is inside each tarball, at
its `<top>/host/release/install`, and no longer published beside it. Since
v2.2.0-alpha.8 a release publishes six files: the same tree
twice, under `tehas-factory-<version>/` and under `tehas-<version>/`, so a
host of 2.0 or 2.1 keeps finding the file it asks for.
get downloads the newest release (or the release or prerelease `--version`
names) of this machine: the asset is `tehas-<version>-linux-<arch>.tar.gz`,
`<arch>` the architecture `uname -m` answers. From 2.3 on it is
`tehas-factory-<version>-linux-<arch>.tar.gz`. The release workflow builds for
`x86_64` only, with `amd64` read as that. A machine whose `uname -m` says
anything else, `aarch64` among them, stops before anything is downloaded,
with the words it answered, and the machine is checked before `minisign` is
installed. It installs `minisign` with apt-get when the host has none, and
checks the `.sha256` and the signature with the key written
into it, which `test/release_install_test.sh` keeps equal to
`host/release/minisign.pub`. The signature's trusted comment has to name this
version and this file, whole. Only after these checks pass does it extract the
release's own installer from the checked tarball, as a regular file at its
exact path, and run it with `--from`, the resolved `--version` and the
arguments it was given; `--from` itself is refused here (64), because get
exists to download. Nothing from the download runs before they pass.
The installer downloads nothing: without `--from` it stops with 64 and names
get. It takes the files under the name `tehas-factory-<version>` when one of
them is in the directory, and under the older name `tehas-<version>` when none
is. A set that is not whole, or fails a check, stops it: the other name is not
tried. It checks the `.sha256`, the signature and the signature's comment
again before it unpacks anything. It runs that release's
`bootstrap.sh root <user>` (not with `--no-bootstrap`), then puts the release in
`~<user>/tehas/versions/<version>`, points `~<user>/tehas/current` at it,
gives both to the user and says to run `tehas setup` as that user. A failed
check or a failed `bootstrap.sh` puts nothing in the user's home. The adapter
host's upstream options, `--upstream`, `--upstream-spki`, `--upstream-cert`
and `--upstream-cert-key`, go through get unchanged to that
`bootstrap.sh root <user>`; the installer holds them to the forms
[the bootstrap page](/bootstrap) gives, and refuses them with
`--no-bootstrap` (64). The path through an adapter upstream is still being
built, does no work in this release, and a factory that has to work names no
upstream. Every download get makes, the newest-release lookup
among them, refuses anything but https, a redirect included.

A host that will not pipe a script can do the same steps by hand. Take the
files of a release, the three older-named ones, with `gh`:

```
gh release download <tag> -R tehas-app/tehas-factory --pattern 'tehas-v*'
```

or with `curl` of the tarball, its `.sha256` and its `.minisig` from the
release's download addresses. Then, in the directory holding the three:

```
sha256sum -c tehas-<tag>-linux-x86_64.tar.gz.sha256
minisign -Vm tehas-<tag>-linux-x86_64.tar.gz -P RWSKGt+bGUcf/pFFK6N3AH4IsoKXMavxd+h5Es5pIZiM9H87h949SG12
tar -xzf tehas-<tag>-linux-x86_64.tar.gz --strip-components=3 tehas-<tag>/host/release/install
sudo sh install --from . --version <tag> boss
```

`-P` takes the key line alone: that is the second line of
`host/release/minisign.pub`, with the key id `FE1F47199BDF1A8A`. Passing the
whole file, its comment line included, fails with "base64 conversion failed".

### What the gate covers, and what a person adds

The pack script is in the fast gate, with `test/pack_release_test.sh`: it packs
from the test's own tree with a stub console and checks the file list, `VERSION`,
the pin lines, that the `.sha256` passes `sha256sum -c`, what a bad argument
costs, that a tree holding a symbolic link is refused, that the sources
`install.sh` reads are covered by `lib/release.list`, and that the command line
above is a command that works. `test/tag_release_test.sh` checks the Adopter
action rule and `test/pack_release_test.sh` the release notes. The release
workflow is not run by the gate and is not written by a work cycle: CI files are
protected, so a person changes it against the interface above.

## Polyfills of pi-rukas features

A polyfill is what tehas does itself for a pi-rukas feature that no release has
yet, so tehas need not wait for the release. It ends when pi-rukas has the
feature. It is only for work pi-rukas has taken on: an issue that asks for the
feature and a pull request that builds it. A feature with no pull request
upstream gets no polyfill; it is asked for upstream first. Each check of a pi-rukas feature asks one function,
`tehas-cycle caps mode <feature>`, given the answer on standard input, where `<feature>`
is a key of `features` in the runner's `--capabilities` answer. It says one of
four things:

| Answer     | When                                                    |
| ---------- | ------------------------------------------------------- |
| `native`   | the answer sets the feature to `true`                    |
| `polyfill` | it does not, and tehas carries `lib/polyfill-<feature>.sh` |
| `off`      | neither                                                 |
| `error`    | the answer could not be read: not a JSON object, or a `features` that is not an object. Status 1 |

`native` wins, so a host stops using a polyfill the moment its sandbox image
has the feature, before the code is removed. The refresh (`continuePr`) and the
planning turns (`planTurns`) are read this way. Neither has a polyfill.

An answer that cannot be read is `error`, never `polyfill`, so a probe that
failed cannot read as a feature tehas should supply. An object with no
`features` key is the answer of an image that has none, and is answered
`polyfill` or `off`.

A polyfill of the feature `<f>` is three things, and nothing else may use it:

- `lib/polyfill-<f>.sh`, with two header lines naming where pi-rukas adds the
  feature: `# Upstream issue: <owner>/<repo>#<n>` and
  `# Upstream PR: <owner>/<repo>#<n>`
- `test/polyfill_<f>_test.sh`, its test
- the lines that call it, each a line of its own ending in `# polyfill <f>`,
  such as the `polyfill)` arm of a `case` on the mode

A polyfill gives the container nothing a cycle does not already get: the
mounts and variables of `tehas work` stay as `console/cycle/tests/work_container.rs` pins them.
What cannot be done that way is not a polyfill; it waits for pi-rukas.

`install.sh` installs every `lib/polyfill-*.sh` of the tree it runs from into
`~/tehas/lib/`, beside the libraries it names one by one, so a host answers the
way the checkout does. A tree that carries none installs none.

`scripts/polyfills.sh` reads a tree and a `--capabilities` answer and nothing
else:

```
scripts/polyfills.sh list               # each polyfill, its upstream issue and pull request
scripts/polyfills.sh check              # each names both and has its test, each marker a polyfill
scripts/polyfills.sh expired caps.json  # the ones the answer makes unnecessary
scripts/polyfills.sh prune caps.json    # remove those: their files and marked lines
```

`prune` checks that each shell file it changed still parses, and exits 1 when
one does not: a marked line that was part of a larger statement. The fast gate
runs `check` on this checkout.
The work is `xtask polyfills` in `console/xtask/`, which the script execs.

### Removed before a release

`scripts/tag-release.sh` does this when the head carries any polyfill. It asks
the pi-rukas that `host/versions.env` follows for its `--capabilities`, in the
image upstream publishes for that commit, or reads the answer from
`--rukas-caps <file>`. When the answer has the feature of a polyfill, it
removes that polyfill on a branch `remove-polyfills-<tag>`, runs the gate there,
pushes the branch, opens a pull request and exits 2 without tagging. A person
merges it and runs the script again. While a pull request from a
`remove-polyfills-` branch is open, the script names it and exits 2 again.
Nothing merges on its own.

A pi-rukas that cannot be asked stops the release with 1: whether a polyfill
is still needed is not known.

Each polyfill it keeps is checked against github.com. When its upstream issue or
pull request cannot be found, or the pull request was closed without a merge,
the release stops with 1 and names it: nothing upstream will replace it, so it
is no longer a polyfill. Name a live pull request in it, or remove it. A
polyfill whose pull request is merged while the answer still lacks the feature
is named and kept: the feature is not released yet, or came under another
name, and a person decides. `check` reads only the tree, so the gate checks
that both lines are there, not that github.com has them.

## bootstrap.sh

Prepares a fresh host with everything tehas and pi-rukas need, at the versions
in `host/versions.env`. See [Bootstrap a host](/bootstrap).

```
sudo ./bootstrap.sh root boss   # the user if missing, system packages, Docker on the systemd driver, docker group, lingering, the slice, then user as boss
sudo ./bootstrap.sh root boss --root-only   # the same, without the user part
sudo ./bootstrap.sh slice       # the slice alone, /etc/systemd/system/tehas.slice
./bootstrap.sh user             # the rest, under the user's home
sudo ./bootstrap.sh dev boss    # let other accounts start a session with tehas dev
./bootstrap.sh check            # change nothing; found and expected version per tool, and the slice
```

Exit 0 when done or `check` found everything, 1 when something failed or
`check` found a tool missing or at another version, 64 on a usage error or
`slice` not run as root.
