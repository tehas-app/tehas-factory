---
title: Bootstrap a host
description: "Preparing a fresh machine to run a tehas factory with bootstrap.sh."
---

# Bootstrap a host

`bootstrap.sh` prepares a fresh machine with everything tehas and pi-rukas
need, at the versions in `host/versions.env`. It is in the top of the platform
repository, next to `install.sh`. It installs tools only: credentials, the
checkouts and tehas itself come after it, on the [new project page](/new-project).

## What the machine needs

- Ubuntu 26.04 on x86_64. The script stops on anything else.
- One Unix user for tehas, and root once, for the first step.
- A private network to reach the dashboard on, and outbound HTTPS to the code
  host, the package and release hosts.
- An OpenAI-compatible model endpoint it can reach.
  [viiwork](https://github.com/janit/viiwork) is one, and the one the example
  instance uses.
- Disk for the sandbox image, plus the product's own needs. What an image already
  on a host costs is what that host reports: `docker image inspect --format
  '{{.Size}}' tehas/pi-rukas:uid$(id -u)` answers the bytes of the one you have,
  and a build needs room above that for the base it pulls and the layers it
  writes; allow for a second image of the same size, the one a rollback tags back.
  Before the first build there is no figure this manual can name, because the
  image is built from upstream's image for the pi-rukas commit `versions.env`
  follows, and that image's own size is what the first build starts from. A
  second tehas
  user on the same host and the same Docker daemon shares the layers up to the uid
  remap and pays again only for the last steps: [the
  host](/host#what-two-instance-users-of-one-host-share) says what the two images
  keep in common and what each keeps to itself. The example host of this manual is
  tehas-tehas, the machine `host.md` describes: 8 CPUs and 15 GB of memory.

## Run it

```
sudo git clone <the platform repository> /opt/tehas   # root's own copy: see below
cd /opt/tehas
sudo ./bootstrap.sh root boss     # 1. as root, naming the tehas user; runs step 2 as boss too
sudo ./bootstrap.sh slice         # only if step 1 could not install the slice, or it changed
sudo ./bootstrap.sh plugins boss --repo <owner/name>  # after the first install.sh: the plugin users and units of boss's instance (and its upstream: see plugins)
sudo ./bootstrap.sh dev boss alice   # optional: let the account alice type "tehas dev"
sudo ./bootstrap.sh clock         # optional, for a host that is a VM: see below
```

Then as the tehas user, in its own checkout:

```
git clone <the platform repository> ~/tehas/platform
cd ~/tehas/platform
./bootstrap.sh check              # 3. one line per tool, and one each for the slice, its rule and its reload unit
./bootstrap.sh user               # 4. after the first ./install.sh: pi-rukas, which needs the console
```

If the platform repository is private, the clone needs the deploy key from the
credentials section first; create that key by hand and come back.

### Root runs its own copy

Root runs `bootstrap.sh` only from a copy of the platform that root owns and
no other account can write: `/opt/tehas`, the one place tehas looks for it.
Never run it as root from the tehas user's checkout, from `~/tehas/versions` or
from `~/tehas/current`: the tehas user, and so anything that runs as that user,
can change those files, and root would run what they hold.

`tehas update`, `tehas setup` and `install.sh` print the commands of a step root
owes, in order and with the names of this host filled in. On a host with no
copy of root's, for the account `boss`:

```
  sudo git clone https://github.com/tehas-app/tehas-factory /opt/tehas
  sudo git -C /opt/tehas checkout --detach v2.2.0 && sudo /opt/tehas/bootstrap.sh plugins boss --repo acme/widget
  then reboot, or run sudo loginctl terminate-user boss and log in again, either of which ends the cycles that run: what runs as boss now does not have the group this puts it in
```

Where root's copy stands already, the first line is this one, and the rest is
the same:

```
  sudo git -C /opt/tehas fetch --tags origin
```

- The address is the repository this host takes its releases from:
  `TEHAS_RELEASE_REPO` where `instance.env` names one, else the one built in.
- The version is the one just installed: the release's tag, or the commit of a
  checkout. It stands on one line with the part, so the part runs only once that
  version is reached. Do not leave it out: the `plugins` part of an older version
  ends well and takes away files that this version needs.
- An upstream in `instance.env` adds its options to the `plugins` line. The
  `dev` and `slice` parts are printed the same way, without the last line.
- A name that has not got its shape is printed as a word in capitals, such as
  `TEHAS_REPO`, for you to fill in. The command refuses the word itself.

A copy that root's own umask closed to the tehas user, as one of `077` or `027`
does, cannot be looked at. The one command printed then is
`sudo chmod -R go+rX /opt/tehas`: run it, and the same tehas command again for
the rest.

Clone without a token in the address. `.git/config` keeps the address as it was
given, and every account on the host can read a copy that stands open.

A copy in `/opt/tehas` that is not root's, that another account or a group can
write in any file or in a folder above it, that was cloned from somewhere else
than the releases come from, or that is no clone at all, gets no command: the
line says what is wrong with it. Put that right as root, or move the copy away and start with the clone,
then ask again.

On a fresh host run `tehas setup` first and this step after it. Setup runs
`install.sh`, which puts the adapter host's program in place, and a unit of a
program that is not there stays down until `install.sh` restarts it.

### 1. `root <user>`

Makes the user when it is missing (`useradd -m`, bash as its shell). Installs
from Ubuntu's packages: Docker with compose and buildx, git, jq, curl,
openssl, rsync, minisign (`tehas update` checks release signatures with it),
shellcheck, unzip and the build tools that compiling two of the tools needs. Adds the user to the `docker` group, enables lingering for it (so
the dispatcher timer runs without a login) and enables the Docker service.

System packages are not pinned. You get what the distribution offers. The
system's jq is for `bootstrap.sh` itself: `user` installs tehas's own jq, the
version `versions.env` pins, into `~/tehas/bin`, which `env.sh` puts ahead of
the system's. The sandbox image and CI run the same version, so a jq program
in tehas behaves the same on the host, in a cycle and in CI.

When Docker runs on cgroup v2 with the cgroupfs driver, it adds
`"exec-opts": ["native.cgroupdriver=systemd"]` to `/etc/docker/daemon.json`,
keeping every other setting and any other `exec-opts`, saves the file before as
`daemon.json.prev` and restarts Docker. A `daemon.json` that is not JSON is
left as it is, and `root` stops with exit 1 and says so.

Then the `slice` step below. On cgroup v1 that step writes nothing, `root`
still finishes, and it says to run `sudo ./bootstrap.sh slice` once Docker uses
the systemd driver.

Last, it runs step 2, `user`, as the tehas user, with `runuser -l`. That is a
new login session, which reads the groups again, so it has the `docker` group
and there is no logout in the middle. A shell of that user that was open before
gets the group at its next login. The services of that user keep their old
groups too when its user manager ran before, as after an earlier login over ssh,
and Docker refuses them. `root` then says so and names the command, `sudo
systemctl restart user@<uid>.service`, and how to see that it worked. It does
not run it for you, since it ends every service of that user, a running cycle
too. Run it before the factory is started. Where a factory runs, `tehas drain
--wait 3600` first. Go on only when it says `drained: no cycle is running` and
`tehas status` shows no planning turn, which drain does not count. After it,
`tehas limit clear` lets the factory start work again. A drain takes the place
of a limit you had set, so set that one again. The user must be able to read the directory
`bootstrap.sh` is in: root's copy in `/opt/tehas`, cloned with root's default
umask, is. `--root-only` stops before step 2, for running it by hand later.

Before step 2 it runs the `plugins` part below for the user's instance, and
it checks that part whole before it installs the first package, so a part
that would stop stops the run before anything is changed. It checks it again
just before it makes it, after the slice. `--repo <owner/name>`,
`--move <id> <path>` and the upstream options below are the `plugins`
part's: without `--repo`, `root` keeps the repository the installed unit
carries. Where it can read none, because no adapter host unit stands and
none is given, `root` goes on: it leaves the adapter host unit and the
callers' drop ins out, and says in one line the `plugins` run that adds
them, with `--repo <owner/name>`. The installer's own `--repo` names where
the releases are, not the instance's, so it is no answer there. Asked by
name, and with any upstream option given, the `plugins` part still stops
where it can read no repository: those runs came for the adapter host.
A source of an upstream credential that `plugins` would refuse stops `root`
before the first package too.

### `plugins <user> [--repo <owner/name>] [--move <id> <path>]`

The system users and units that run plugins for the instance of `<user>`,
apart from that user. `root` runs it too; run it alone after the first
`install.sh`, when the instance directory exists. Every name is
`tehas-<role>-<id>`, 17 characters whatever the instance is called: the role
is `ad` (the adapter host) or `op` (the operator), and `<id>` is the first 8
hex digits of the SHA-256 of the instance directory's path. The id is taken
the first time and kept in `/etc/tehas/instances/<id>`, which holds the path.
From then on the record counts, not the hash. For each instance it makes:

- the group `tehas-<id>`, with `<user>` alone in it: every other member is
  taken out on each run. The services of `<user>` get the group once its user
  manager starts again: after a reboot, or with
  `sudo systemctl restart user@<uid>.service`;
- the users `tehas-ad-<id>` and `tehas-op-<id>`, each with a group of its own
  name, no home and no login shell;
- `/var/lib/tehas/<id>/`, root's, with `view` (the user's, group
  `tehas-op-<id>`, 2750: setgid, so what the user writes there takes the
  operator's group; the views the operator reads), `sock` (the adapter
  host's, group `tehas-<id>`, 2750: its sockets, which only `<user>` can
  open), `fetch` (root's, group `tehas-<id>`, 0770: the jobs `<user>`
  writes), `staged` (the adapter host's, group `tehas-<id>`, 0750: what the
  fetch-only run fetched), `op` (the operator's own, 0700) and `door`
  (root's, group `tehas-<id>`, 0751: the operator's socket, which systemd
  makes and only `<user>` can open; root's, so no plugin user can put
  another socket in its place);
- the units `tehas-ad-<id>.service` (the adapter host),
  `tehas-af-<id>.service` (its fetch-only run) and `tehas-af-<id>.timer`
  (each 15 minutes), and `tehas-op-<id>.service` (the operator) with
  `tehas-op-<id>.socket`, which listens for it and starts it at the first
  ask, from
  `host/plugins`, in `/etc/systemd/system`. They run the programs in
  `~/tehas/libexec`, and are skipped until `install.sh` puts a program
  there. No release carries the operator's program, `tehas-operator`, and
  no install puts it there, so the operator's unit stays skipped: it is not
  started with no socket to listen on, and `systemctl --failed` does not
  list it. Each sees an empty home but for the programs, read-only, with
  `~/.config/tehas`, `~/tehas/state` and the instance directory hidden.
  The adapter host is ordered before `user@<uid>.service`, the user manager
  of `<user>`, so at a shutdown it stops after that manager and the cycles
  under it, and a cycle can still report its end through it. It is an order
  only: an adapter host that fails or is not there holds back neither the
  manager nor a login. A login that comes while the host is being stopped
  waits for its end, 5 seconds at most. A host whose unit has no such line, from
  2.2.0-beta.1 or before, works on as it did and gets it from the next
  `plugins` run, which `tehas update` and `./install.sh` name;
  [Limit and drain](/operating#limit-and-drain) says what a shutdown leaves.
  An idle adapter host holds about 14 MB of memory of its own, measured with
  version 2.0.2 of the plugin. The figure is `Anonymous` in
  `/proc/<pid>/smaps_rollup`, which root can read. It leaves out the pages of
  the program's file, about 17 MB. The host compiles the plugin at its start,
  for some 4 seconds, and its resident memory then peaks at about 117 MB, with
  the file's pages: `VmHWM` in `/proc/<pid>/status`.
  The operator has no network. The timer is enabled only where the
  instance names an upstream: the fetch it starts has a job only there,
  a run that names none takes out a timer an earlier run enabled, and
  the run that names an upstream enables it again;
- `/etc/sudoers.d/tehas-<id>`: `<user>` may start, stop and restart the
  adapter host and the operator, and start the fetch-only run, as one full
  `/usr/bin/systemctl` command each, and nothing else. `install.sh` restarts
  them through it;
- for each of `<user>`'s callers of the adapter host, `tehas-dispatch.service`,
  `tehas-cycle@.service`, `tehas-mcp.service` and
  `tehas-plugin-gate.service`, the drop in
  `~/.config/systemd/user/<unit>.d/tehas-adapter.conf` with
  `Environment=TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/<id>/sock`, read and
  written as `<user>`, never as root; one that bootstrap did not write, one
  `<user>` cannot write, or a `tehas-adapter.conf.new` beside it that is not
  a regular file, stops the run before any change. The write looks again:
  one that bootstrap did not write and that came after that check is left
  as it is, and the run stops there.
- the person's socket file `~/.config/tehas/adapter-sock.env`, whose first
  line is the mark and whose second is
  `TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/<id>/sock`: the same check rule and
  the same owner `<user>` as the drop ins, the mark naming the file as one
  bootstrap wrote. `host/env.sh` exports its lines into every login shell,
  so the person's commands find the adapter host's socket without the
  units' environment. Clearing the drop ins removes this file too.

The drop ins and the person's file come with the adapter host's unit,
and there is no other road: every call of a factory goes through the
adapter host, and its callers reach it through the socket directory. A
run that leaves the unit out writes no drop in and no socket file and
takes out the ones an earlier run wrote. Where `root` has no upstream
option and no repository to keep, it leaves the adapter host's unit out
too and names the `plugins` run that adds it.

The mode `2750`, owned by `<user>` with group `tehas-op-<id>`, is exactly
the view root core accepts: core refuses one that is not setgid, that has
group write or any bit for others, that is a link, or that is missing.
What already stood in the view before a run keeps its old group until
core writes the view again.

`--repo` names the instance's repository, the `TEHAS_REPO` of its
settings, which root does not read. The adapter host's unit carries it as
`Environment=TEHAS_REPO=<owner/name>`: the host serves a route table's calls
for that repository only, and holds the adapter when a table is installed and
the unit gives it none. The value is held to `owner/name` before anything is
written: one slash, and each side one or more ASCII letters, digits,
dots, dashes and underscores, the rule the host and the settings hold
`TEHAS_REPO` to. Any other value, such as one with a space, a newline, a
quote, a `$`, a `%`, a `;`, a backslash or a second slash, stops the run and
changes nothing. Without `--repo`, a run keeps the repository the
instance's installed `tehas-ad-<id>.service` already carries, so only the
first run, and the first after the change that brought `--repo`, needs it.
Root reads that unit only when it is a regular file, not a link, owned by
root and not writable by its group or others; it takes only its one
`Environment=TEHAS_REPO=` line and holds the value to the same `owner/name`
rule. A unit in any other state, or with no such line, more than one or a
value of another shape, gives no repository, and the run stops before any
change, names the command with `--repo` and says which of these it met. A
`--repo` given wins over the unit. A user with no instance yet needs none.
After the first install, `install.sh` prints the command with the
instance's `TEHAS_REPO` filled in. A renamed repository means running
`plugins` again with the new name; the unit is written again and restarted
if it runs.

`--component-max` names the instance's cap on a component ask, in bytes: a
whole number of mebibytes from 1 MiB to 64 MiB, the rule the setting
`TEHAS_PLUGIN_COMPONENT_MAX` holds. The door's unit carries it as
`Environment=TEHAS_PLUGIN_COMPONENT_MAX=<bytes>`: the poll that sends an ask
and the door that reads one must read the same number, so an ask the parts
let through always reaches the door whole. Without the option a run keeps
the number the installed `tehas-op-<id>.service` already carries, and a unit
that names none gets the default `33554432`. `install.sh` stops with 78
when the unit's line and the instance's setting name different numbers, and
names the `plugins` run with `--component-max` that pairs them.

`TEHAS_ADAPTER_AGENT_UID` in the adapter host's unit names the uid of an
agent that gets a socket of its own. It may name up to 64 uids, one space
between two, and the socket then admits each of them. A list needs quotes in
the unit: `Environment="TEHAS_ADAPTER_AGENT_UID=<uid> <uid>"`. A word that is
no uid, an empty place between two, a uid named twice, a uid of a list that
has no row in `/etc/passwd` or a 65th one stops the host with 78 before it
opens a socket. The host reads the line only when it starts, so a new user
needs a restart of the adapter host.

The users of the socket share its places: it serves three connections at
once, and one user can hold all three. The host closes a connection past them
at once and reads nothing of it. The caller was not served, gets the answer
`unavailable` as from a host that is not there, and may try again after a
short wait.

No run of `bootstrap.sh` writes the line, and without it there is no such
socket. Two things hold where somebody adds it. The adapter host does not know
`TEHAS_READ_ONLY`, so an agent that writes its own frames to the socket can
write to the code host from a read-only instance. And a uid may be that of
`<user>` only where `/etc/group` does not list `<user>` in the group
`tehas-<id>`. This command does list it, so on an instance it made each agent
needs a uid of its own.

The path through an adapter upstream is still being built, does no work in
this release, and a factory that has to work names no upstream.

The upstream of the adapter host is given the same way, as the instance's
`TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
`TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, each
option at most once:

```
sudo ./bootstrap.sh plugins boss --upstream https://adapter.example.org:8443 \
  --upstream-spki "<pin>[ <pin>]" \
  --upstream-cert /etc/tehas/upstream/boss/adapter.crt \
  --upstream-cert-key /etc/tehas/upstream/boss/adapter.key
sudo ./bootstrap.sh plugins boss --upstream direct   # no upstream
```

`--upstream` takes `direct` or an https address of a lower case host name
and an optional port, with nothing after them and no IP address (the rule
holds the shape, not the route: `https://localhost` and
`https://gw.localhost` are names it takes, and many resolvers send them to
the loopback address without a lookup; the pins still bind the target); an
address needs the other three in the same run, and none of the three goes
without it. `--upstream-spki` is one argument: one or two different sha256 pins of
the upstream's server key, 64 lower case hex characters each, one space
apart. `--upstream-cert` and `--upstream-cert-key` are absolute paths whose
parts are ASCII letters, digits, dots, dashes and underscores, with no `..`
and no empty part. These are the rules the settings hold the four to, so no
value can carry a newline, a quote, a backslash, a `$` or a `%` into the
unit. A value out of its form, an option given twice or a set that is not
whole stops the run with 64 and changes nothing. `tehas setup` writes the
four values to `instance.env` and prints this run with the instance's
values ([tehas setup](/tools-setup#tehas-setup)).

The unit then carries `Environment=TEHAS_ADAPTER_UPSTREAM=<url>`,
`Environment="TEHAS_ADAPTER_UPSTREAM_SPKI=<pins>"`,
`LoadCredential=upstream-cert:<cert path>` and
`LoadCredential=upstream-key:<key path>`, and the
[drop in](#the-drop-ins-of-the-plugin-services) beside it says both
`LoadCredential=` sources again. systemd reads the two files as root when the
unit starts and hands the adapter host copies it alone can read.
`--upstream direct` takes the four lines out. Without an upstream option,
a run keeps the four lines of the installed unit and its drop in, read as
the repository is read; the two `LoadCredential=` sources are read from
the drop in alone, so unit and drop in take them from one render and can
never disagree. A unit or a drop in with some of the four lines, or a
value out of its form, stops the run with no change, and the message
names the `plugins` run with the instance's upstream settings, which
names the upstream again and writes the drop in. The unit of the adapter host settles the rest: wherever its unit stands the part brings the callers' drop ins and the person's socket file (above), upstream named or none. Every adapter host unit stops
for good, with no
restart, on 78 and on 243, systemd's exit when it cannot load a
credential.

Keep the two files in `/etc/tehas/upstream/<user>/`: the directory root's
and 0700, the key root's and 0600, the certificate root's and 0644 or 0600.
Before any change, `root` and `plugins` walk each path as root, one part at
a time from `/` as the kernel does, following every link where they meet it,
a relative one from the directory that holds it, up to 40 links. They stop
with 78, naming the path and what failed, when it does not end at a regular
file root can read, when a link met on the way, a directory the walk passes
through or the file it ends at is not root's, when such a directory or the
file is one its group or others can write, or when the key's file has any
bit for its group or others (0600 or stricter). So a link may point
elsewhere, through more links, but each of them and each directory on the
way is root's. Neither reads the files: only the paths.

`install.sh` reads the four lines of the installed `tehas-ad-<id>.service`
before it changes anything and stops with 78 when they differ from the
instance's settings, `direct` and no line counting as no upstream. Its
message names the line that differs and the `plugins` run with the
instance's values. It reads the unit text, never the files; an instance
with no record or no adapter host unit is not checked.

When it is done it compares the whole unit with the one its own version
writes, and where they differ it names the `plugins` run in a `later:` line.
The text comes from `./bootstrap.sh adapter-unit <id> <instance directory>
<owner/name>`, which any account may run and which changes nothing. A drop in
of root's is no difference. After `tehas update --to` an older version nothing
is said: the unit of the newer one stays.

Root reads the instance path as `<user>`: the first line of
`~/.config/tehas/instance-dir`, trimmed of spaces and tabs as the settings
trim it, only from a regular file, at most 4096 bytes, within 10 seconds.
A pointer file there that `<user>` can see but cannot read stops the run
before any change. If `<user>` cannot search `~/.config/tehas`, the pointer
reads as absent.

It stops, before any change and naming what failed, when: the instance path
is not a plain absolute path (letters, digits, `.`, `-`, `_` and `/` only);
the instance directory is not owned by `<user>`, asked as `<user>`;
a name it would make belongs to something else (an account, a group, a unit
or a directory it did not make for this instance); a record is malformed or
two records name one path; another account than root can write
`/var/lib/tehas/<id>` or a directory above it; or a plugin user could write
`~/tehas/libexec` or a directory above it; or another account than root can
change the unit templates in `host/plugins` or a directory above them; or
the instance is recorded, its view is gone and its sudo rule does not name
`<user>` (or there is no rule), whether the instance directory is there or
not. A directory made again is no proof the instance is `<user>`'s, so root
clears the instance first, as below. Run
again, it changes nothing, but for what it mends: a unit that is not enabled
is enabled again, a unit whose text changed is restarted if it runs, and each
directory of the instance is set back to its mode, so a view left at 0750 by
an earlier release becomes 2750. A host set up before this release runs
`sudo ./bootstrap.sh plugins <user>` once to bring its view to 2750.
The units run the programs in `~/tehas/libexec` only; `install.sh` with
`TEHAS_HOME` elsewhere says so and restarts nothing.

A moved instance directory is refused: a path with no record, while a
record names a path that is gone, stops the run. Record the move with
`sudo ./bootstrap.sh plugins <user> --move <id> <path>`, which keeps the id,
or clear the instance as below when it is gone for good. The move is the
instance of `<user>`'s, and its record is written only once every other check
holds. When the instance moves to another login user, the user it was made
for before, and every other member but `<user>`, leave the group
`tehas-<id>` at once in `/etc/group`, and bootstrap says so. Once all of
them have left, bootstrap removes, as each of them, its drop ins
`tehas-adapter.conf` that bootstrap wrote for the instance. It leaves one
that bootstrap wrote for another instance without a word, and names each
other one it leaves there. Root's time limit of 10 seconds holds each
removal, and bootstrap reads what it did from a file of root's once it has
ended. When a removal fails or does not end within that limit, bootstrap
names that user's drop ins to remove by hand and goes on with the move. A
daemon-reload of that user's user manager is then that user's to do. Its
programs that run now keep the group `tehas-<id>` until they end, and until
then they still reach the instance's `fetch` and `staged` directories under
`/var/lib/tehas/<id>`; bootstrap ends none of them.
`loginctl terminate-user <user>` ends its user manager and every session it
has open. The programs of its login sessions (ssh, console, tmux or screen,
nohup) run in session scopes, not under its user manager, so stopping
`user@<uid>.service` alone ends none of them. Its cron and at jobs run outside
its sessions, so `terminate-user` does not end them; a reboot does. A set group
ID file of the group `tehas-<id>` that it made while it was a member gives the
group to whoever runs it, past both: root finds those with
`find / -path /proc -prune -o -type f -gid <gid> -perm -2000 -print` and
removes them.
`grep -lE '^(Gid|Groups):.*\b<gid>\b' /proc/[0-9]*/task/[0-9]*/status` names a program
that it finds still holding the group; a run that prints nothing does not
prove that none does, since a program that keeps starting a copy of itself can
fall out of the glob.
They do not reach the adapter host's sockets once the run has restarted the
units: the units carry the login user's uid, they are written again for the
new user and restarted if they run, and the adapter host closes a connection
from any other uid.

To clear an instance that is gone for good, as root, with `<id>` its id and
`<gid>` the number of its group (`getent group tehas-<id>`): first remove the
rule `/etc/sudoers.d/tehas-<id>`, so no user can start a unit again;
remove `tehas-adapter.conf` from `tehas-dispatch.service.d`,
`tehas-cycle@.service.d`, `tehas-mcp.service.d` and
`tehas-plugin-gate.service.d` under `~/.config/systemd/user` of the user it
was made for, as that user, then a daemon-reload of that user's user manager
(`systemctl --user daemon-reload`, as that user);
`systemctl disable --now tehas-ad-<id>.service tehas-af-<id>.timer
tehas-af-<id>.service tehas-op-<id>.socket tehas-op-<id>.service`; remove
those five files and the folders `tehas-ad-<id>.service.d`,
`tehas-af-<id>.service.d` and `tehas-op-<id>.service.d` from
`/etc/systemd/system` and run `systemctl daemon-reload`;
`rm -rf /var/lib/tehas/<id>`; take every member out of the group,
`gpasswd -M '' tehas-<id>`, so no new login gets it;
`userdel tehas-ad-<id>` and `userdel tehas-op-<id>`; end every program that
still holds the group: `loginctl terminate-user <user>` for each user that was
in it, and their cron and at jobs, or reboot; remove each set group ID file of
the group
(`find / -path /proc -prune -o -type f -gid <gid> -perm -2000 -print`);
check that
`grep -lE '^(Gid|Groups):.*\b<gid>\b' /proc/[0-9]*/task/[0-9]*/status`
prints nothing; if it prints anything, a file name or an error, end what it
names and run the find and this check again. A run that prints nothing does
not prove that no program holds the group, since a program that keeps starting
a copy of itself can fall out of the glob, so keep the group `tehas-<id>`,
with no members, instead of running `groupdel`: a group that stays is never
handed to a new group, and its gid then reaches nothing once
`/var/lib/tehas/<id>` is gone; and last remove the record
`/etc/tehas/instances/<id>`. The id of an instance comes from its path, so
with the group kept, bootstrap refuses a new instance at the same path. To use
that path again, root renames the kept group,
`groupmod -n tehas-<id>-gone tehas-<id>`, which keeps its gid taken so it is
never handed on, then runs bootstrap; or the user makes the instance at
another path.

#### The drop ins of the plugin services

Beside each of the three services `bootstrap.sh` writes a drop in,
`tehas-ad-<id>.service.d/zzzz-tehas.conf` and the same for `tehas-op-<id>` and
`tehas-af-<id>`. It says the unit's own `[Service]` lines again, read from the
unit itself: every one but those that name the program, its account, its
settings, its restarts and its time, memory and CPU. So the protections, the
paths a service may write and the adapter host's two `LoadCredential=` sources
are in it. An image built with distrobuilder writes a drop in of its own for
every service at each start of a system container, which sets some of these, and
in a privileged container more of them; the name of the drop in here sorts after
the image's, so the unit's lines are the ones systemd takes. On a plain host the
drop in says what the unit says. A drop in of your own that is to win over it
needs a name that sorts after `zzzz-tehas.conf`; `MemoryMax=` and `CPUQuota=`
are not in it, so for those any name does. A run writes a drop in that is not
there or has other text, and restarts its service if it runs. With nothing to
change it restarts nothing, but for three cases, each until systemd has taken
the restart: a unit that systemd has not read since its file changed; an adapter
host or operator whose process is older than its unit or drop in, also where
only the time of the file is newer; and one whose unit or drop in has a time
ahead of the clock. The `override.conf` that `systemctl edit` writes sorts
before it, so for a line both have, the drop in here wins.

What systemd takes is not yet what the process gets: a container may refuse
systemd the mounts or the network of its own that a line asks for. So at its end
the run proves the adapter host and the operator on the running process:
`NoNewPrivs` in `/proc/<pid>/status` is 1, and the operator's
`/proc/<pid>/ns/net` is another than process 1's. systemd sets both some moments
after the process begins, so the run looks again for about 5 seconds, at the
process that is the main one then. Then the process has to show that it serves:
the adapter host's holds the listening socket in `mcp/`, the last it opens, and
the operator's has taken up the socket systemd gave it. The adapter host
compiles its component at each start before it listens, about 5 seconds on a
fast server, so the run waits up to about a minute for that. An adapter host of
2.1 opens no socket in `mcp/`: one start of it that has held its socket in
`sock/` for about a minute counts as one that serves, so each run waits that
minute, and up to one more where it opens the socket late. The same start of the
same process has to be active still at the look after it. A service that does
not hold, or that cannot be read, is a line that names it, and the run ends with
1, with everything written; `root` does the user part first and says it last. So
is one that does not serve in that time, one that did not start, one that
failed, with any status, or whose end systemd does not tell, and that no other
process follows; for the operator, with plugins off, that is a line only and
does not end the run with 1. Where the adapter host is down, the last line says
so, and that a factory does no work without it. Where systemd refuses a start,
the run prints what systemd said. Where it refuses a restart, the process from
before the change still runs, with the lines of then: that is not proven either,
for the operator with plugins off too, and the run ends with 1. The next run
finds an adapter host or an operator whose process is older than its unit or
drop in and restarts it. It does not find a socket or a timer whose restart was
refused, as those have no process: only the run that was refused names one, and
root restarts it by hand with `systemctl restart`. A service that does not run
though its program is there is started, also after a `systemctl reset-failed` by
hand, and what an earlier start ended with is not read. One that this run
started and that has ended is not proven, whatever it ended with. One that a
person stopped with `systemctl stop` stays stopped, unless the run changes a
unit or enables one: the run says that it is stopped and how to start it. Its
socket stays as it is too, but one that failed is started. A service that only
does not run is proven neither way, and the run says so. No release carries the
operator's program yet: while plugins are off the run says nothing of it, and
while they are on one line says so, and that the update that brings it says when
to run this step. The fetch-only run, `tehas-af-<id>`, has a process only while
it fetches, so its process is not read. In a container, with an upstream named,
the run starts it once and reads whether systemd got its mounts.

| Service | Where the host does not give it its protections |
| --- | --- |
| `tehas-op-<id>`, the operator, which runs the plugins | It does not run. It looks at itself at each start and again before each job: `NoNewPrivs`, that its network has no interface but `lo` and the fallback tunnels the kernel puts into each new network, up or not, and no address and no route but the loopback's. It ends with 77 then, or when it cannot read that twice in a row, with a line in `journalctl -u tehas-op-<id>`. Its service is not restarted, but its socket starts it for each new ask, until systemd's limit of starts stops the socket too; root's step starts both again |
| `tehas-ad-<id>`, the adapter host, and `tehas-af-<id>`, its fetch-only run | Neither looks at itself, as a factory does no work without them. Each run writes the whole drop in and tries it, for each of the two by itself. Where a container refuses the mounts of one (status 226), that one gets a drop in with five lines alone, `NoNewPrivileges=`, `LoadCredential=`, `ProtectProc=`, `ProtectKernelTunables=` and `ProtectControlGroups=`, and is started again; the last line of the run names it and the file. Where the service ends with 226 with those too, the whole drop in is put back, and the run says that the service is down and ends with 1. A privileged container without nesting is such a host: no factory runs there, nor did one with 2.2.3. Where the service fails with the five lines for another cause, or does not open its socket in time, the lines stay until the next run, and this one names what it saw and ends with 1 |

In a container that refuses, each run restarts the adapter host to try. Once the
container takes the mounts, the next run leaves the whole drop in; there is no
file to take out by hand. The run can try only a program that is there: where it
came before `install.sh` put the adapter host in place, the adapter host is down
with 226 in such a container, `tehas adapter check` says so, and this run once
more starts it. Behind an upstream that check ends with 78 also when all is
well: its lines on the units hold, its status says nothing there. Read
`systemctl status 'tehas-*'` and `journalctl -u 'tehas-*'` instead, as the alert
of `tehasbot health` says there.

There are two ways out: let the container nest (`security.nesting=true` in LXD
and Incus), start it again and run this again; or run without plugins, with
`TEHAS_PLUGIN` off. On a host that is no container the first is not said:
`journalctl -u tehas-op-<id>` says there what stands in the way. With plugins
on, a run in a container that refuses any of
this ends with 1 and names what helps. With plugins off nothing waits for the
operator, so the run says the same in one line, its last, and ends with 0. It
reads `TEHAS_PLUGIN` as the user from the instance's `instance.env`, as the
settings load does, and runs none of that file. Where a line there is more than
a plain `NAME=value`, such as an `if` or a file it reads in, root cannot tell
for certain, so plugins count as on and the last line says so. The last line
names each service that is down or not proven, not the operator alone.

Later, [tehas adapter check](/tools-adapter#tehas-adapter-check) reads the same
processes on the host, names the service and what it is without, and says who
mends it: root's step, or the host. `tehasbot health` keeps the alert
`plugin-units` meanwhile; the alert is served with the health file, so it says
no more than where to look. An account that is not root cannot read the link
`ns/net` of another's process, so these two compare the number of the kernel's
file `/proc/<pid>/net/dev`, which each network has once.

The programs of these units lie in the home of `<user>`, in
`~/tehas/libexec`, as `install.sh` puts them there without root. So the unit's
lines and the operator's look at itself hold what a plugin or an answer from
outside may do, and not `<user>`, who can put another program there. Whoever
may write that home is trusted with what the units may do.

The adapter host's unit of an instance with no upstream carries a list of
addresses it may not reach too, `IPAddressDeny=`: the loopback, private,
link-local, carrier, metadata and multicast ranges. The list is a second
fence. The program refuses these addresses itself, on the very address it is
about to connect to and on each redirect again, before it opens a socket. In
an unprivileged system container systemd cannot apply the list, and it does
nothing there; the program's own refusal is the one that holds.

### `slice`

```
sudo ./bootstrap.sh slice
```

Installs three files from `host/slice` in the checkout, reloads systemd and
starts the slice. It takes no arguments and reads nothing from the instance, the
user's home or the network. The first is the slice itself,
`/etc/systemd/system/tehas.slice`, the same on every host:

```
[Slice]
MemoryMax=75%
CPUWeight=100
```

The slice is where every sandbox container runs, under one memory limit of
three quarters of the host's memory. Without it no container starts and the
dispatcher holds. [The host](/host#the-slice) says what it is for.

`MemoryMax=75%` is a share of the memory the host had when systemd last read the
unit, so memory added to a running host does not reach the slice by itself. The
other two files make it follow:

| File | What it is |
| --- | --- |
| `/etc/udev/rules.d/96-tehas-memory-online.rules` | `SUBSYSTEM=="memory", ACTION=="online"` asks systemd-udevd to start the unit below when a memory block comes online |
| `/etc/systemd/system/tehas-slice-reload.service` | A `Type=oneshot` that runs `systemctl daemon-reload`, so systemd works the percentage out again |

A oneshot unit and not `RUN+=` in the rule: udevd kills a `RUN` that runs too
long, and many blocks come online at once. systemd coalesces the requests of one
group of blocks into the one run of a oneshot that has not finished, which is
also why the unit bounds its run with `TimeoutStartSec=60` and a start limit: a
reload that hung would hold every memory-online event after it in the same
unfinished run. `tehas update` bounds the same call at 60 seconds for the same
reason. The unit names `/usr/bin/systemctl` by path: that is where Ubuntu's
usr-merged systemd puts it.

Memory going offline needs nothing of its own: the slice shrinks at the next
reload. What reads the limit is `console slice`, with one `systemctl show
tehas.slice -p FragmentPath -p ActiveState -p MemoryMax` per poll, so the
dispatcher's next poll after a reload sees the new number.

To read what the slice has now, and to see a reload that did not happen:

```
systemctl show tehas.slice -p FragmentPath -p MemoryMax
systemctl status tehas-slice-reload.service
```

Root is needed for exactly this: writing the files under `/etc` and reloading the
system manager. Docker places containers under the system manager, so a slice
of the tehas user cannot hold them. The step adds no sudo rule, no package and
no Docker setting.

What it does, in order:

1. It stops with exit 64 if it is not root or was given an argument.
2. It asks Docker for its cgroup driver and version. Anything but the systemd
   driver on cgroup v2 is refused and nothing is written. The fix is
   `"exec-opts": ["native.cgroupdriver=systemd"]` in `/etc/docker/daemon.json`
   and a restart of Docker.
3. If each file under `/etc` equals its shipped one and systemd has the slice
   loaded from a file with a memory limit and does not report the file as
   changed since it read it (`NeedDaemonReload=no`), it prints
   `bootstrap: slice part already in place` and changes nothing. A reload
   that failed after an update leaves the old limit in force beside an equal
   file, and a run that wrote two of the three leaves the rule beside no unit:
   neither is in place, and the step writes what is owed again.
4. Otherwise it writes the three files, runs `systemctl daemon-reload`, asks
   udevd to re-read its rules with `udevadm control --reload-rules` (bounded,
   and a warning rather than a failure where there is no udevadm: the slice
   itself is installed either way), then runs `systemctl start tehas.slice`,
   and stops with exit 1 if the slice has no memory limit after that.
5. It prints one line with the file systemd loaded, the limit in bytes, and
   whether `systemd-oomd` is active. That last part is information: tehas
   neither uses nor needs systemd-oomd, and the step does not touch it.

Run it again when an update of tehas changes one of the three shipped files.
`./install.sh --check` compares the slice file only, and its `Slice:` line reads
`DIFFERS` when that one has changed. `./bootstrap.sh check` reports all three,
each `in place`, `missing` or `differs`, and says nothing about whether udevd has
read the rule: the commands that say the files are current do not say the limit
moved. `tehas update` cannot run this step, because it runs as the tehas user.

Another limit for one host goes in
`/etc/systemd/system/tehas.slice.d/override.conf`, written by root. The step
never writes or removes that file.

### Optional: `clock`

```
sudo ./bootstrap.sh clock
```

Keeps the wall clock right on a host that is a virtual machine, which is what a
VM restored from a save needs. It takes no arguments, reads nothing from the
instance or the user's home, and installs nothing on a host that is not a VM.

A restored VM starts with the clock of the moment it was saved, so it is behind
real time by the whole time it was off. Two things follow, and the step deals
with both:

- **The guest agent.** With `qemu-guest-agent` running, the hypervisor can set
  the clock of the guest at all. `clock` installs the package from Ubuntu and
  runs `systemctl enable --now qemu-guest-agent`, so the unit is started now and
  starts at the next boot. On bare metal (`systemd-detect-virt --vm` gives no
  answer) nothing is installed: there is no hypervisor to ask.
- **chrony stepping.** chrony's own default is `makestep 1 3`: it steps the
  clock only in its first three updates after boot, and slews the difference
  after that. A slew of hours takes hours, and a clock behind real time is
  enough for the code host to refuse the JWT of the adapter's app, which stops the queue. The step
  writes `/etc/chrony/conf.d/tehas.conf`:

  ```
  # Written by bootstrap.sh clock. A restored VM starts with the clock
  # of the moment it was saved; stepping is the only way back within seconds.
  makestep 1 -1
  ```

  `-1` means step at any point after boot, whenever the offset is over a second.
  The file is mode 644 in a directory of 755, and an earlier file of that name
  is kept as `tehas.conf.prev`. Then it restarts chrony, because the drop-in is
  read only at its start.

Only chrony is stepped. The step asks `systemctl is-active --quiet` after the
units `chrony` and `chronyd`, in that order, and writes nothing unless one of
them is active: Ubuntu names its unit `chrony`, other distributions `chronyd`.
A host where neither is active is reported as it is and left alone, and the step
ends 0 because that is an answer. A host where systemd cannot be asked at all
fails with 1 and says so, rather than reporting a step it did not do. The status
line names both halves, so a host that needs one of them and got the other says
so on one line. A guest agent that will not start, or a chrony that will not
restart, is reported and the step ends 1; the other half is still done. The copy
that keeps the old drop-in as `tehas.conf.prev` is a step of its own: when it
fails, the step stops there and says what it could not keep, so the file it was
meant to save is never written over with nothing kept.

`check` does not report this step: nothing about the clock stops an install, and
what is wrong shows up as a refused JWT instead. The step is not run by `root`
or by the installer, so a host gets it when a person runs it. On a VM that is a
tehas host, run it once; run it again after an update of the platform that
changes the file above.

### Optional: `dev <user> [<login>...]`

Lets other accounts on the host start a session with `tehas dev`, each under
its own name. Run it after tehas is installed, and again to add an account or
after an update of the platform.

It makes the group `tehas` and puts the named accounts in it, writes one
`sudo` rule for that group, and installs `/usr/local/bin/tehas` for everyone.
The rule is checked with `visudo` before it is installed, and nothing is
changed if an account does not exist. It does not put anyone in the `docker`
group. What a member can and cannot do is on [The host](/host).

### 2. `user`

`root` runs this for you. Run it by hand as the tehas user after
`root --root-only`, or again later. Installs under the user's home, each tool in its own place:

| Tool                              | Where                                  | From                          |
| --------------------------------- | -------------------------------------- | ----------------------------- |
| Node and npm                      | `~/tehas/tools/node`                   | Release archive, checksum     |
| `jq`                              | `~/tehas/bin/jq`                       | Release binary, checksum      |
| `tsc`                             | `~/tehas/tools/tsc`, linked as `~/tehas/bin/tsc` | npm's tarball, checksum |
| Bun                               | `~/.bun/bin`                           | Release archive, checksum     |
| Pi, `ctx7`, `parallel-cli`        | `~/tehas/tools/npm/<name>`, commands linked into `~/.local/bin` | npm tree, pinned by lockfile  |
| Rust, then `vipune` and `oo`      | `~/.rustup`, `~/.cargo`                | rustup, then `cargo install`  |
| `codebase-memory-mcp`             | `~/.local/bin`                         | Its installer, pinned release |
| pi-rukas                          | `~/tehas/repos/pi-rukas`, the commit `PI_RUKAS_FOLLOW` names (the instance's in `instance.env`; else from a checkout the newest tag of the line in `versions.env`, from a release the commit it pinned) | Its repository, then the steps below |

It installs no `gh`. The update leaves the `~/tehas/bin/gh` an older `user` put
there, for a version before 2.2 that the update goes back to runs it, and
`env.sh` puts `~/tehas/bin` first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls: run a `gh` of your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2. Every release archive
is checked against a SHA-256 in `versions.env` before it is unpacked. The directories it makes under the home are `bin/`, `tools/`,
`repos/` and `tmp/`, and `install.sh` counts them, beside the ones it makes
itself, as a home tehas owns: a home prepared by `bootstrap.sh user` and not yet
installed is accepted rather than refused. `tools/` is one of them for the same
reason `bin/` is: `env.sh` puts `tools/node/bin` first on the `PATH`. The three npm tools are pinned the same way, by a tree beside
`versions.env` rather than by a download: `host/npm/<name>/package.json` names
one version and `host/npm/<name>/package-lock.json` fixes every package in that
tree by hash. `bootstrap.sh` copies the two files to `~/tehas/tools/npm/<name>`
and installs them with `npm ci`, which refuses a package whose hash does not
match the lockfile, so a tool's dependencies are as fixed as the tool. Before it
installs anything it checks each tree against `versions.env`: the file's
SHA-256, and the version its `package.json` and its lockfile name. It stops
with nothing installed when they do not agree. A new tree is built beside the
installed one and moved into place only once `npm ci` succeeded, so an install
that fails leaves the tree that worked and the commands linked into it.
`parallel-cli` is pinned this way only as far as npm goes: its own install script downloads the binary it runs,
and the lockfile says nothing about that download.

For `user`, a pinned tool counts as present only when its tree is installed
too: the lockfile under `~/tehas/tools/npm/<name>` has the SHA-256 that
`versions.env` records. A host that already had one of these tools at the same
version, from a bootstrap that installed it into npm's global tree, therefore
reinstalls it from `host/npm` on the next `./bootstrap.sh user` and drops the
global copy. `check` reports such a tool as `DIFFERS`, with "not the pinned
tree" after the version it finds on the `PATH`, since `user` would replace it.

The last step puts the pi-rukas clone on the commit followed and builds it
there: its prompts, the packages of its extension and its bundles, with the log
in `~/tehas/tmp/pi-rukas-install.log`. Then it links each skill into
`~/.pi/agent/skills` and, last, the bundles as
`~/.pi/agent/extensions/pi-rukas`. It takes that last link away before it moves
the clone, so a `pi` you start by hand on the host in the meantime, or after a
run that stopped, has no pi-rukas. A folder or a file of your own in the place
of that link stops the step before the clone is touched.

In `~/.pi/agent/skills` it takes away links to skills of the clone that the
commit no longer has. A link there with the name of a pi-rukas skill is pointed
at that skill, also when it is yours, and a file with such a name makes way for
the link. A folder of your own with such a name stays, and the run says so; only
the link to that skill which pi-rukas's own installer once put inside it goes.
Your links under other names, to skills that are still there, stay.

These are the steps the sandbox base takes, the same for pi-rukas 2.2.0 and for
the later ones, which have no `install.sh`. The step writes no `mcp.json` and no
`settings.json`: those are `install.sh`'s. It stops when the clone is not on that
commit or holds changed files. `check` calls pi-rukas `MISSING` when Pi has no
link to the bundles of the clone, when they are older than its files, or when a
file of it is changed; the next `user` builds it again. Do not run `pi install`
for pi-rukas on a tehas host: Pi
would load it twice. An image `ghcr.io/trail-openers/pi-rukas:latest` that a
bootstrap of long ago left stays until it is removed by hand.

The commit it installs is named by the console, the one reading of
`PI_RUKAS_FOLLOW` the sandbox build uses too. A release carries its console in
`libexec/`, so its first `user` run installs pi-rukas. A checkout has no console
until `install.sh` has built one into `~/tehas/libexec`: its first `user` run
prints `bootstrap: pi-rukas waits for install.sh, then run ./bootstrap.sh user
again` and finishes, and `check` reports pi-rukas as `after install.sh`. Run
`./bootstrap.sh user` once more after the first `install.sh`.

pi-rukas comes from the repository named in `versions.env`, at the commit
`PI_RUKAS_FOLLOW` names: from a checkout, the newest tag of the line
`versions.env` gives; from a release, the commit the release pinned. An
instance that sets `PI_RUKAS_FOLLOW` in `instance.env` wins, as it does for the
sandbox image, so the clone and the image follow one pi-rukas. `user` and
`check` load the instance's settings the way every command does, once a console
is there to load them: from `TEHAS_INSTANCE_DIR`, else
`~/.config/tehas/instance-dir`, else `~/.config/tehas`, as the account that runs
them sees it. Settings that do not load stop `user` and `check` with 78 before
anything is installed. With no console yet the instance is not read, and
pi-rukas waits for `install.sh` anyway. `root`, `slice`, `dev` and `clock` never
read it. Each run moves the clone to that commit,
and `check` reports a clone behind it as `DIFFERS`. A clone already on the
host is pointed at that repository before it is fetched. The clone is only a
copy of upstream, so its tags follow upstream and the fetch takes them by force:
a release tag upstream re-points is fetched anyway, rather than stopping the
run. A commit the fetch did not bring, such as a release's pin that no tag or
branch upstream holds any more, is then fetched by its id. A fetch or a
checkout that fails says which, and gives git's own words, before
`bootstrap.sh user` exits.
[The host](/host#pi-rukas-comes-from-upstream) says how the sandbox image
follows the same commit.

A release carries `vipune` and `oo` ready made, in `libexec/tools/` of its
tarball, built once on Ubuntu 24.04 under the release's signature.
`bootstrap.sh user` puts them where `cargo install` would, and keeps them when
they answer their pinned version here. On an older glibc they do not start,
and `bootstrap.sh` compiles them instead, which takes a few minutes; so does a
checkout, which carries none. The rest is quick. Rust is also what
`install.sh` builds the cycle console with.

Deno is no longer installed. A host set up before that still has `~/.deno`;
nothing uses it and `bootstrap.sh` does not remove it.

### 3. `check`

Changes nothing. Prints each tool with the version found and the one expected,
then the system tools, Docker's compose and buildx, Docker without sudo, and
lingering. Exit 1 if anything is missing, at another version, or an npm tool
not on its pinned tree. `./install.sh --check` runs it as its `Dependencies`
line.

A line that begins with `note:` says that git is newer than the newest one that
tehas was tried with, or that its version could not be read. Everything goes on
as before, and the exit status stays.

The last three lines are the slice and the two files that keep its limit honest:
`tehas.slice`, `96-tehas-memory-online.rules` and
`tehas-slice-reload.service`, each `in place`, `missing` or `differs`, by
comparing what is under `/etc` with the file in the checkout. They do not change
the exit status, and they compare files: a limit that did not move is on
`systemctl show tehas.slice -p MemoryMax`.

## A download that breaks

A download that fails is tried once more, after 30 seconds, as the sandbox
build tries its apt steps: a connection cut short or a mirror caught mid-sync
then costs half a minute rather than the run. That covers `apt-get update` and
`apt-get install` of `root` and of `clock`, and the release archives and files
`user` fetches by checksum: Node, jq, tsc, Bun, `rustup-init` and the
codebase-memory installer. The same holds for `npm ci` of each pinned npm
tree, `cargo install` of `vipune` and `oo`, the codebase-memory installer's
own download of its archive, for which the checked installer is run again, and
the fetches of the pi-rukas clone: its tags, and the commit it is moved to when
the clone does not hold it yet. The retry is said on a line of its own, naming the file's address
or what the step fetches:

```
bootstrap: the download of the package lists failed, trying once more in 30 seconds
```

A second failure stops the step as before. A download cut short leaves nothing
behind that a later run could take for a kept one. A file that arrives whole
but does not match its SHA-256 in `versions.env` is never tried again: `user`
stops with `checksum mismatch`.

## Running it again

It is safe to run again. A tool already at its version is skipped. A tool it
owns that is at another version is replaced with the pinned one. An npm tool at
its version is skipped only once its pinned tree is in place. To change a
version, edit `host/versions.env` (the version and, for an archive, its
checksum; for an npm tool, the SHA-256 of its lockfile, regenerated with
`npm install --package-lock-only --ignore-scripts` in that directory under
`host/npm`), run `./bootstrap.sh user`, rebuild the sandbox image and rerun the
contract test before a cycle uses it. On an installed host `bootstrap.sh user`
ends with `sandbox/build.sh --if-moved`, so the image follows the pi-rukas
clone it just moved and the instance's `sandbox.Dockerfile`; a tool version the image takes still needs the rebuild.
When the installed `~/tehas/versions.env` is not the one of the tree it runs
from, the installed tehas is another release, whose `build.sh` would check the
image against its own versions. Then `bootstrap.sh user` builds nothing and
says so, and the `install.sh` of the new release builds the image.

An update that brings a changed `versions.env` to a host prints
`later: .../bootstrap.sh user`. Neither `install.sh` nor `tehas update` runs
it. Run `./bootstrap.sh user` yourself once the update has finished and no
cycle is running. [The host](/host#configuration-comes-from-git) has the
details.

A tool of the same name installed elsewhere by someone else is left alone. The
pinned one comes first on the `PATH` that `env.sh` sets.

## Two traps the script handles

Both were found installing the example host by hand. The script deals with
them; they are here so the error is recognisable if it comes back.

- **`codebase-memory-mcp` refuses a group-writable directory.** Ubuntu's default
  umask leaves `~/.local` and what npm creates in it group-writable, and the
  installer stops with `install_dir_group_or_world_writable`. The script removes
  group write from `~/.local`, `~/.local/bin` and `~/.local/lib` first.
- **`parallel-cli` needs its download script.** Installed with npm's scripts
  switched off, the package arrives without its binary and answers
  `binary not found`. The script installs that one tree with scripts on. The
  tree is pinned by its lockfile; the binary the script fetches is not, so that
  download is the one part of this tool the pin does not cover. The tool is a
  hosted search service and is not logged in.

## Credentials

Not created by the script. All of them go in `~/.config/tehas/`, mode 600,
never in git.

**The factory's identity.** [The adapter's app](/adapter-app). `tehas setup
--new-app` makes it in your browser, and `tehas setup --app-id <id>
--app-key-file <key>` takes one you have. Its key goes in
`~/.config/tehas/adapter-app.pem`, mode 600, and its ID in `instance.env` as
`TEHAS_ADAPTER_APP_ID`. tehas makes the app's tokens itself, an hour each, and
nothing on the host holds a long-lived adapter token. A `GH_TOKEN` in
`~/.config/tehas/env` is refused. The app is used for reading the queue and
label events, relabelling and commenting, editing the description of a pull
request to say where its preview is, pushing the cycle's branch and opening
the pull request.

- Check it with `tehas adapter check`: it must say the installation
  reaches the product repository.
- The key never enters a cycle's container. A cycle gets a token narrowed to the
  product repository, with Contents and Pull requests write and Issues read,
  and the app installed on that repository alone limits the rest.
- The tokens have no expiry date to note: tehas makes a new one every hour.

**The deploy key.** For a private platform repository, a read-only deploy key:

```
ssh-keygen -q -t ed25519 -N "" -f ~/.config/tehas/deploy_key
git -C ~/tehas/platform config core.sshCommand \
  "ssh -i ~/.config/tehas/deploy_key -o IdentitiesOnly=yes"
```

Add `deploy_key.pub` to the repository's deploy keys without write access.

**The bot's git identity.** `git config --global user.name` and `user.email`
for the tehas user. `tehas work` refuses to start a cycle without them.

## What is proven

`bootstrap.sh` was written from a hand install of the example host. On that
host `check` passes and a second `user` run changes nothing. A run from scratch on a
fresh machine has not been done. Expect to fix something the first time.

The `slice` step is tested, not yet seen on a host. So is the `clock` step:
the cases stub the probe, the time service and the package manager, and nobody
has restored a VM and watched the clock come back within seconds.
