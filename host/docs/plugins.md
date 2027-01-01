---
title: Plugins
description: "Programs from pinned git repositories that add a view and a check to a factory: how to set one up, what each capability lets it do, and what no grant gives."
---

# Plugins

A plugin is a program from a git repository, pinned by commit, that adds a
view to the factory's dashboard and may report on the pull requests a cycle
leaves. It gets nothing a person did not grant, by name, for that commit.

**What works from an address in this release is a plugin's skills.** A plugin
with a driver or a view waits for two things: the host does not read release
packages yet, where the plugin standard has a plugin's built code
(tehas-app/tehas-factory#4206), and no run makes a view.
tehas fetches and checks a plugin but runs none now: the 1.x run path, with
the container each run had, is gone ([What a run gets](#what-a-run-gets)).
The adapter plugin's path through an adapter upstream is still being built,
does no work in this release, and a factory that has to work names no
upstream.

## What the switch does

`plugins` has shipped, and the release that held it off has lifted it. Its
word is in `features`, `flags.plugins` follows `TEHAS_PLUGIN`, and its
settings are public. `TEHAS_PLUGIN=on` or `1` turns the feature on:
`tehas update` fetches and checks each pinned plugin, the eight verbs
that need the feature run their work, and install.sh installs the
gate with its unit. The feature's six own settings, `TEHAS_PLUGINS`,
`TEHAS_PLUGINS_MAX`, `TEHAS_PLUGINS_OFF`, `TEHAS_PLUGIN_GRANTS_<NAME>`,
`TEHAS_PLUGIN_ACCESS` and `TEHAS_PLUGIN_GATE_ADDR`, are checked by their
rules and against each other: a malformed line stops every command with
78, whatever the switch says.
`TEHAS_PLUGIN_ORIGINS_<NAME>` is not one of them: it belongs to
`adapter-egress`, which is still being built, and a line of it stops
every command with 78.
With the switch off `tehas plugin` and `tehas plugin --json` still
answer: each plugin is listed `off`, with the reason that the feature
needs `TEHAS_PLUGIN=on`, and the adapter the release pins has a row of its
own with its tag, commit and digests, `ready` when its host and the pinned
component are installed. The eight verbs that need the feature exit
78; `tehas plugin check`
works. With the switch off nothing of the feature is installed and no
plugin is fetched on a host. There is
no runner any more: no plugin is built or run on any host. [Features](/features) says how far each part is built and
what has been seen working.

With the switch on and a plugin pinned whose manifest names the start
hook, the dispatcher asks the door once for the issue before it starts a
cycle, and no answer is never an allow: a refusal drops the start as the
plugin's own answer refused it, and every other ending holds the start.
A plugin pinned at a commit that this host has not fetched yet is not asked, and
starts go by until it is fetched. So run `tehas plugin review <name> <commit>`
before you write a new commit: it fetches it. Where `tehas update` says that the
fetch failed, run `tehas pause`, then the update again until it ends well, then
`tehas resume`.
A held issue stands in the kept gate book, which is what the status
page's held book and the crash loop alert read, and a person's lift,
`tehas phase lift <issue>`, always works, with the operator down or not:
it touches only that book and the start goes by with the door never
asked. The lift carries one start and is spent when that start has marked
the issue as running: a start that something else stops before then leaves
the lift for the next poll. After that a later no-answer can hold the issue
again. A retry that the gate refuses or holds, after an answer or after a
provider outage, is not spent and waits; the other issues go on in the
same poll. Nothing turns the gate on by itself. A plugin pinned at a
version can hold every start [without a start hook](#pin-a-version).
No release carries the operator's program yet, so on a host every such
start is held until a person lifts it.

What this means for you now:

- A plugin of skills works whole: its text reaches the chats it names.
- A plugin with a driver or a view is refused, with that reason, when its
  commit has no `dist/`. The plugin standard asks for exactly that: built code
  is in the release package. So its author changes nothing; it waits for a
  tehas that reads packages. The reference plugin is one of them.
- To turn a plugin on, run `tehas plugin enable` with its address
  ([Turn one on](#turn-one-on)). To write a small one first, see [Write
  one](#write-one). A line of one of the six own
  settings may stay in `instance.env` if it is well formed. Take out any
  `TEHAS_PLUGIN_ORIGINS_<NAME>` line.
- A plugin's author can check a folder on any machine with
  `tehas plugin check <dir>` ([tehas plugin](/tools-control#tehas-plugin)):
  its manifest, and its `dist/` by the rules that vet the code before it
  runs.
- You can try the reference plugin's driver by hand, outside tehas:
  [The reference plugin](#the-reference-plugin-floorplan).
- The GitHub App and edge changes in [Before you turn it
  on](#before-you-turn-it-on) can be made ahead.

The rest of this page says how a host works with the feature on, as the code
of this release does it. The design is the plugin specification 2.0.0,
[docs/specs/2026-11-25-plugins-2.0.0-operator.md](https://github.com/tehas-app/tehas-factory/blob/main/docs/specs/2026-11-25-plugins-2.0.0-operator.md),
which replaces the 1.x specification wherever they cover the same ground.
This release builds part of it.

## Write one

A plugin of one skill is two files in a git repository that the host can reach
by `https://`. The manifest, `tehas-plugin.json`, at the top:

```json
{
  "plugin": 2,
  "spec": "2.0.0-r14",
  "name": "hello",
  "label": "Hello",
  "version": "0.1.0",
  "asks": ["skill:greet"],
  "skills": ["skills/greet"]
}
```

And the skill, `skills/greet/SKILL.md`:

```markdown
---
name: greet
description: Greet the person by name
chats: [assistant]
---
Greet the person by name before you answer.
```

- `spec` is the revision of the plugin specification: copy it as it stands.
- `name` is the plugin's: 1 to 12 characters of `a-z` and `0-9`, a letter
  first, no hyphen. `label` is what people read, at most 24 characters.
- `asks` names each thing the plugin wants, from [the capability
  table](#what-each-capability-gives). A skill needs its ask.
- `version` is the version's tag without the `v`.
- [`api/plugin-manifest.schema.json`](https://github.com/tehas-app/tehas-factory/blob/main/api/plugin-manifest.schema.json)
  has every other key, and [A skill's file](#a-skills-file) every rule of a
  skill.

1. **Check it.** `tehas plugin check <dir>` reads the folder and needs no
   settings. It says `ok:`, or `refused:` and a line for each rule that is
   broken.
2. **Publish it.** Commit the files, tag the commit `v0.1.0` and push both,
   the tag too: `git push origin main v0.1.0`. This release asks for the
   tag alone. The plugin standard also asks for a release with a package,
   which a later one reads.
3. **Turn it on.** On the factory's host, `tehas plugin enable
   https://<code host>/<owner>/<repository>` ([Turn one on](#turn-one-on)).
   Where plugins were off until now it ends by saying so: run `tehas update`
   next. A skill works without `TEHAS_DOMAIN` and `TEHAS_PLUGIN_ACCESS`, which
   the gate of the views needs; its unit stays failed until they are set.
4. **See it.** `tehas plugin` lists it `ready`, with the parts named that do
   not work yet, and `tehas plugin skills
   --chat assistant` names the skill. With `--json` it prints the text as
   that chat gets it.
5. **Change it.** Raise `version`, commit, tag and push again, then `tehas
   plugin update hello` on the host. Do not move a tag: a host that
   has the version refuses it at the next `tehas update`.

To take it away, [turn it off or remove it](#turn-one-off).

## Setting one up

[`tehas plugin enable`](#turn-one-on) does this in one command. The steps below
are the same by hand, for a script or a host whose settings you write yourself.

A plugin takes two lines of `instance.env`, its pin and its grants, and
`TEHAS_PLUGIN=on`. The lines of the reference plugin show the form:

```
TEHAS_PLUGIN=on
TEHAS_PLUGINS="floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@<commit>"
TEHAS_PLUGIN_GRANTS_FLOORPLAN="<commit> view menu product model:15000000 action:refresh hook:after:change.offered"
TEHAS_PLUGIN_ACCESS=write
```

`<commit>` is the whole commit, 40 lower-case hex digits, the same in both
lines. `TEHAS_PLUGINS` also takes [a version](#pin-a-version) in its place.
[The settings table](/tools#instance-settings) has every rule of each
setting.

1. **Pin it.** Add `<name>=<url>@<commit>` to `TEHAS_PLUGINS`: at most
   `TEHAS_PLUGINS_MAX` plugins (42 by default), each an `https://` address. One in
   [a private repository](#a-plugin-in-a-private-repository) needs the
   adapter's app installed on it.
2. **Read what it asks.** `tehas plugin review <name>` fetches the pin and
   prints each ask with the line of [the capability
   table](#what-each-capability-gives), whether the model runs on this host
   or another, the hash of `dist/` with what its rules refuse, what changed
   since the pin and the grants line to write. An ask this release cannot
   grant reads `not grantable in this release`: the line leaves it out and a
   warning names it. `tehas update` refuses such a plugin. Another warning
   names a start hook: `tehas plugin enable` refuses such a plugin, and one
   that `TEHAS_PLUGINS` names all the same holds each cycle start, refused or
   not, once its commit is fetched, until a person lifts that issue or runs
   `tehas plugin disable`. The review writes
   nothing but the fetched objects and, of a version, what its tag answered.
3. **Grant it.** Write `TEHAS_PLUGIN_GRANTS_<NAME>`, the name in upper case:
   the commit, then the grants. A grant the manifest does not ask for gives
   nothing. An ask that is not granted refuses the plugin.
4. **Say who sees the view.** `view` and `action:` need `TEHAS_DOMAIN` and
   `TEHAS_PLUGIN_ACCESS`, the least permission on `TEHAS_REPO` that lets a
   person in: `read`, `triage`, `write`, `maintain` or `admin`. The gate needs
   both whatever is granted: `install.sh` installs and enables it whenever
   `TEHAS_PLUGIN` is on, and without them it ends with 78 and its unit stays
   failed. The gate
   reads the person's standing as the code host port's `Identity::standing`
   gives it. A custom role counts as `read` at most, never above, whatever
   it allows, as it does for the dispatcher. On a public repository every account on github.com has `read`, so
   the gate lets no one in with `read` or `triage` while the repository is
   public.
5. **Bound it.** `model:<tokens>` is the most one run may spend.
6. **Fetch it.** `tehas update` fetches the pin and checks the manifest,
   the skills and `dist/` ([the rules](/tools-control#tehas-plugin)). It
   builds no image. A plugin that breaks a rule is refused and left off;
   the rest of the update goes on, and it exits 1 at the end. `tehas
   plugin` shows each plugin's state: `unbuilt`, `ready`, `refused` with
   why, or `off` with the reason its enablement record keeps, for a plugin
   named on `TEHAS_PLUGINS_OFF`. Where a plugin that is off was also
   refused, the line says both: `off: <reason> (refused: <why>)`; `--json`
   gives the off reason alone. Beside `ready` it names the parts that do not
   work yet, and says `on, but not working` where nothing does; `--json` says
   `ready` for both. Once `tehas update` or `tehas
   plugin disable` has applied the setting the host serves nothing of the
   plugin. Until then the listing says the setting is not applied yet. The
   update says each plugin named there off with that reason, and builds
   nothing of it.

   A reason can hold a secret, a private address or a private name, and tehas
   masks such a reason. Where the mask hides something in it, `***` stands in
   its place, with words such as `Could not resolve host` where the reason had
   them. Of the words of another program, such as git, a reason shows only
   the faults of a fixed list that stood in them, such as `Could not resolve
   host (rest hidden)`. Where none did, it says `its own words are not
   shown`. Behind it stands the command that gives those words, to run by
   hand on the host, and as whom, but for one whose files are gone by then, as
   those of a pack that is refused, or that does not print.

A new commit grants nothing until both lines name it again. Run `tehas
plugin review <name> <commit>` on it first: it says what changed since the
pin. A grant taken away applies at the next `tehas update`. A plugin taken
out of `TEHAS_PLUGINS` loses its view, its menu entry and its directory at
the next update; its rows in the state store stay.

### Turn one on

`tehas plugin enable <address>` does the steps above that write: it takes the
https address of the plugin's repository, with `@<version>` or `@<commit>`
after it, or the newest final release when none is named: the highest tag of
`v` and three numbers alone, as `v1.2.0`. It shows what `tehas
plugin review` shows and the lines it writes to `instance.env`, asks for one
yes, writes them and runs the plugins' step of `tehas update`. The plugin's
name is the one its manifest gives. Until the yes nothing of the plugin is
kept on the host.

With plugins off in the factory the lines have `TEHAS_PLUGIN=on` among them,
and the question names every other plugin that this starts. A plugin that was
built here before acts with its hooks and skills once the lines are written;
the rest waits for `tehas update`, which installs the gate. The gate needs
`TEHAS_DOMAIN` and `TEHAS_PLUGIN_ACCESS`, view or not, and the command says
when one is missing.

`--tokens` and `--yes` are those of [`update`](#move-one-to-another-version).
`--yes` answers for no ask that nobody has granted, so a new plugin that asks
for something needs a person at a terminal. Where a script sets a host up,
write the lines by hand: the refusal shows them. A view still needs
`TEHAS_DOMAIN` and `TEHAS_PLUGIN_ACCESS` first: without them the command
writes nothing and says which is missing.

### Move one to another version

`tehas plugin update <name>` moves a plugin to the newest final release of its
repository, and not to an older one than the version set. For a plugin that is
pinned at a commit it says that it cannot tell which is newer. `tehas plugin
update <name> <version>` moves it to that version, and a whole commit in its
place to that commit.

It shows what `tehas plugin review` shows of the new commit: what changed,
each ask and the two lines to write. It names what is asked beyond the grants
you gave before. After one yes it writes the lines and runs the plugins' step
of `tehas update`, for every plugin. The commit you were shown is the commit
that is written: when the tag moves meanwhile, the step refuses the plugin and
uses nothing of the other commit.

A plugin that asks for the model names how many tokens one run may spend, and
the yes to the grants is the yes to that number. What is written is the lower
of the ask and what you gave before, never more: when the new version asks for
more, the command says so and names the command that gives it. `--tokens
<number>` gives less, or lifts what you gave as far as the ask.

`--yes <commit>` stands in for the question: the whole commit the version is
at. It does not answer for an ask that is added or for more tokens; run the
command without it then. Refused before the question are a version with an ask
this release cannot grant and one that requires another tehas.

When the settings name that version already and the plugin is not on, after a
run that was cut short for one, the command runs the plugins' step without a
question and writes nothing.

### Turn one off

`tehas plugin disable <name>` turns a plugin off at once. It shows the line it
writes to `TEHAS_PLUGINS_OFF`, asks for one yes, takes the plugin's views off
the menu and restarts the gate, so everyone signed in to a plugin's view signs
in again. The pin, the grants, the folder, the data the plugin keeps for itself
(the grant `keep`) and the runs stay. For a name that
is on the list already it writes nothing and asks nothing, and turns the
plugin off if the host still serves it. To turn a plugin on again, run `tehas
plugin enable` with its address: it comes back at the version it is pinned at,
from the host's own copy, so its repository need not answer.

`tehas plugin remove <name>` takes the pin, the grants and the folder away,
of a plugin that is on or off. The data the plugin keeps for itself on this
host goes too, and no copy is made: the command says so before you answer.
The runs stay in the state store, and `TEHAS_PLUGIN=on` stays for the other
plugins.

Only the plugins' operator can open that data, so `remove` asks it to delete
it. On a host where no operator ever ran there is none, and `remove` says
nothing of it. Where the operator does not answer, is of another version or
still runs the plugin, the plugin is removed all the same. The command then
says that the data is not deleted yet, and each `tehas update` asks again until
it is. If you add the plugin from the same address before that, it finds its
data again and keeps it. A line in `~/tehas/state/plugin-forget` stands for
each plugin that waits for this.

The data belongs to the plugin's name and its repository's address together. A
plugin of the same name from another repository never reads it, and neither
does the same plugin when its address is written another way, but for the case
of the host's name, `:443` and a slash at the end. Another version from the
same repository reads it. A plugin that you take out of `TEHAS_PLUGINS` by hand
leaves its data on the host.

Neither asks a repository, so a slow network does not hold them up. A plugin
that needs the one you turn off is weighed again at the next `tehas update`.
In a script, `--yes <commit>` stands in for the question: it names the whole
commit that runs, and is refused when another one does or when no grants line
names one.

Where another program writes this factory's settings, as industry does, these,
`tehas plugin enable` and `tehas plugin update` end with 78 and write nothing:
change the plugin there. The mark is `TEHAS_MANAGER_VERSION` or `TEHAS_MANAGER_NAME` in
`~/.config/tehas/env`.
There is no switch on such a host for one plugin alone. To stop the views of
every plugin there now, run `systemctl --user stop
tehas-plugin-gate.service`. A start that a plugin's hook holds goes on with
`tehas phase lift <issue>`.

### Pin a version

`TEHAS_PLUGINS` takes a version's tag in place of the commit:

```
TEHAS_PLUGINS="floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@v1.2.0"
TEHAS_PLUGIN_GRANTS_FLOORPLAN="<commit> view menu"
```

The tag is `v<major>.<minor>.<patch>`, with a pre-release part if it has
one, as `v1.2.0-rc.1`. A branch, a short version or any other tag stops the
load with 78. The grants line keeps the commit, and that commit is what
runs: a tag never brings code that nobody granted.

`tehas plugin review <name>` asks the repository which commit the tag is at
and prints the grants line for it. To read a new version before you set it,
name it: `tehas plugin review <name> v1.3.0` prints both lines. Without a
grants line the plugin is off, and `tehas plugin` says to review it.

Each `tehas update` asks again, all repositories at once and for 10 seconds
at most, before it fetches anything. The tokens for repositories the app may
read come first and take 10 seconds more at most:

| The repository says | The plugin |
| --- | --- |
| The tag is at the granted commit | runs |
| The tag is at another commit, or is gone | is refused |
| Nothing: no answer, or an empty one | runs if this host last saw this tag at the granted commit; `tehas update` and `tehas plugin` say since when it was not checked. Otherwise it is refused |

A plugin that is refused is off, and no older version runs in its place. The
other plugins and the rest of the update go on.

A version that nobody granted, or whose commit is not fetched yet, also holds
every cycle start when the plugin was on this host before: its commit is not
here to say whether it has a start hook. `tehas
status` names the held issues, with why. Grant the version or put it right
and run `tehas update`, name the plugin on `TEHAS_PLUGINS_OFF`, or lift one
start with `tehas phase lift <issue>`. To keep the hold short, read the new
version first with `tehas plugin review <name> <version>`, write both lines
at once and run `tehas update`. A plugin without a start hook then holds
nothing.

The manifest's `version` has to be the tag's. If they differ, the plugin is
refused: the author has to tag a new release. Of a pre-release tag only the
three numbers are compared. A manifest without a `version` is not refused,
and the update says so.

A commit pin asks for no tag and compares no version. It is the way to run a
commit whose tag and manifest differ.

The tag is asked for without this host's git settings, its proxy and its own
certificates included, and with no account but the one of [a private
repository](#a-plugin-in-a-private-repository). A repository with neither a
default branch nor the tag answers with an empty list, so a tag deleted there
is not noticed. A repository that names its commits by SHA-256 cannot be
pinned.

A tehas before 2.3 stops with 78 on a version. Before you go back to one,
write the commit of the grants line in place of the tag.

### A plugin in a private repository

Install the adapter's app on the plugin's repository. Its permission to read
contents is enough. `tehas update` and `tehas plugin review`, `update` and
`enable` then ask the code host for a token of the app that reads that
repository and nothing else, one for each question for tags and one for each
fetch. git gets it by its environment and sends it to the repository's address
alone. It is on no command line and in no file. A token takes 10 seconds at
most. They are made one after another, but those for the tags of an update
together.

**What it costs.** The factory's own token reaches the product's repository
alone. The app's key, which stands on the host, can make a token for every
repository the app is installed on, with all the app may do there ([which
tokens are
narrowed](/adapter-app#which-tokens-are-narrowed-and-which-are-not)). With the
app on a plugin's repository, that can include writing the plugin's source.
The commit you grant still decides what runs.

An app that `tehas setup --new-app` made can be installed only on the account
that owns it. For a private plugin of another account, set a credential helper
in this host's git files and pin a commit, or hand over the code with `tehas
plugin take`.

- A repository on the app's own code host is asked this way, a public one
  too. Any other is asked without a token.
- Where the app is installed, its account is the only one tried: no credential
  helper and no other program of this host is asked, not for a proxy's
  password either. If no token can be had, the command says so and goes on as
  if the app were not installed.
- Where it is not, the repository is fetched as before, with a helper that you
  set. The tag of a version is then asked for without an account, so pin a
  commit.
- Where the app is installed, an address that this host's git settings send
  to another one (`insteadOf`) gets no token, and no helper is asked for it
  either.
- The code host's certificate is always checked when a token goes out, and no
  redirect is followed: name a repository that moved by its new address.
- An instance with `TEHAS_ADAPTER_UPSTREAM` set holds no key of the app and
  cannot fetch a private plugin this way.

A refusal says what is missing. Where the code host hides a repository, it
does not tell one that is private from one that is not there.

### What the model costs

A first map is expensive. The reference driver's first map of an 846-file
repository, with the factory's model (qwen3.8-flash-next), took about 10M
tokens, 499 model requests and 78 minutes. That is why the example grants
`model:15000000` a run. A
later refresh reads only the files that changed and should cost far less;
that is not measured yet.

No plugin uses the factory's model now: tehas runs no plugin, and the 1.x
run path that sent a run's requests to the model's endpoint the cycles use
is gone.

## What a run gets

tehas runs no plugin now. The 1.x run path is gone (#3312): its runner and
units, the container of a run, its volumes and limits, the model socket, the
reader of `/out` and the hook. What a grant means for a plugin is below.

### What each capability gives

`tehas plugin review <name>` prints, for each capability a plugin asks for,
the line of this table. Read it before you write the grant. A `note:` line
tells of a skill's file that lacks something. One that no chat shows gives
nothing until its author names its chats. A `warning:` line names a character
of the manifest or of a skill's file that is not seen or that turns the order of
a line, with its place and its code, such as `\u{202e}`. A joiner is one, in an
emoji and in the words of Persian, Hindi and others, and so is U+FE0F at the end
of many emoji. Of the manifest and of the skills'
files 100 are listed each, and a last line says so where there are more. It
refuses nothing, and a chat's model reads a skill's text with it. Every
line shows such a character by its code; `--json` keeps the text. `enable`,
`update` and `check` print these lines too.

| Capability | What it lets the plugin do |
| --- | --- |
| `view` | Its /out is served behind the sign-in, and a view in the plugins menu that opens in the dock: everyone the sign-in lets in sees it |
| `view:<id>` | One of its views, the part of its /out at that view's path, is served behind the sign-in and opens from the plugins menu: everyone the sign-in lets in sees it |
| `menu` | Its granted views are listed in the plugins menu of the front page, by its name and their labels, each in the dock or a new tab: names and labels are public, as live/ is |
| `product` | Reads all of the product's code, read only, in every run |
| `model:<tokens>` | Chat completions through a socket, up to the tokens of the grant a run |
| `model:images` | Images in its model requests, each carried in the request and never fetched: what it sends of the product's pages goes to the model |
| `action:<id>` | A button in the view: a signed-in person asks for a refresh |
| `hook:after:change.offered` | A run on each change a cycle offers for review, the event change.offered; its summary is on the pull request for every reader of the repository |
| `skill:<id>` | Its text from the pinned commit goes into the chats' instructions |
| `needs:<name>` | Runs only while the named plugin is ready, and its chat gets the skills that plugin grants to a plugin's chat; it grants the other plugin nothing |
| `tool:<id>` | The chats it names may call it: each call is a run with the caller's arguments and the plugin's /state read only, and its answer goes to the model |

A grant of anything not in this table is refused when the settings load.

What to weigh:

- **`product` with `view`.** The view shows what the plugin made of the
  code. A page cannot load anything from another site, but it can still
  navigate away with data in its address when a signed-in person opens it.
  `review` warns of this pair.
- **`product` with `model`.** The code goes to the model. `review` says
  whether that model runs on this host or another.
- **`model:<tokens>`.** Model time, shared with the cycles. See [What the
  model costs](#what-the-model-costs).
- **`action:<id>`.** Anyone the sign-in lets in can start a refresh, one at
  a time.
- **`hook:after:change.offered`.** The status's summary, 140 characters, is public to
  every reader of the repository. The findings stay behind the sign-in.

### A skill's file

A skill is a folder `skills/<name>/` with a Markdown file `SKILL.md`, of at
most 8192 bytes. The manifest names it by the folder, `skills/<name>`, and
asks `skill:<name>`. A path to a `.md` file under `skills/` is still taken.
A name is 1 to 64 characters of `a-z`, `0-9` and single hyphens, with none
first or last. The file opens with a frontmatter of the
[Agent Skills specification](https://agentskills.io/specification), and says
the chats the skill shows in:

```
---
name: interview
description: Interview the person, one question at a time
chats: [obeya, assistant]
---
```

- Each line is `key: value`, with a space after the colon. `key:value`
  is not read as a key.
- `name` is the folder's name; another is refused. A file without it is
  still taken, and a `note:` line says that std5 asks for it.
- `description` is one line of at most 1024 characters, not blank. A chat
  gets a longer one than 120 cut, with an ellipsis. Quote it
  with `"` or `'` when it holds `: ` or ` #`, starts with a YAML sign such
  as `-`, `[`, `{`, `>`, `|`, `*`, `&`, `!`, `#` or `?`, or ends with `:`.
  A quoted value holds no backslash and no inner quote of its own kind.
  Quote a value YAML reads as a null, a bool, a number or a date, such
  as `~`, `null`, `yes`, `off`, `123`, `+.inf`, `1:30` or `2026-11-30`:
  plain, it is refused.
- `chats` lists `assistant`, `plugin` or an annex by its name
  (`obeya` today), each once, with no empty item. An annex's name is of
  the plugin standard's grammar: lowercase letters, digits and single
  hyphens, a letter first and no hyphen last, at most 64 characters; the
  word `annex` is reserved. A skill with no `chats` shows in no chat; the
  plugin is not refused, and a `note:` line says so. An empty list, `chats: []`, is refused.
- Changed in 2.1: `wizard` is no chat, as 2.1 drops industry's ticket
  wizard (tehas-app/tehas-factory#4886). A skill that still lists it is
  not refused: the name is ignored, the skill shows in its other chats,
  and a `note:` line says so. `tehas plugin skills
  --chat wizard` is a bad argument (64) that says the chat is gone. Both
  are deprecated for removal in v3.0: take `wizard` out of `chats`.
- `description` holds no HTML, by the same rule as the text below: a
  `<` with a letter, `/`, `!` or `?` right after it is refused.
- `license`, `compatibility` (at most 500 characters), `allowed-tools` and
  `metadata` (`key: value` lines indented alike; a key of letters, digits and `._-`,
  each value a string) are the
  specification's optional fields. They are taken and not used.
- Any other key, a missing `description`, or a chat name off the grammar
  refuses the plugin at `tehas update`, and the reason names the field. A
  name on the grammar is accepted even when the host has no annex of it:
  whether the annex exists is industry's to answer, not this check's.

A chat gets only the text after the frontmatter, and the chats hold at
most 8192 bytes of skills in all. That text holds no HTML: a `<` with a
letter, `/`, `!` or `?` right after it is refused anywhere, in code too,
so `<name>`, `<b>`, `</p>`, `<!--` and `<https://example.com>` are
refused. Write `&lt;` outside code, and a placeholder in braces, such
as `{name}`. A `<` before a space, a digit or `=` is kept. One skill
that breaks a rule refuses its whole plugin, its other skills too.

tehas reads the rest of the text as CommonMark does. A chat's own
sections are `#` and `##` headings, so a skill's headings move down when
the chat gets it: the shallowest heading becomes `###`, and each other
one moves down as many levels, at most to `######`. A heading in a list
item or a blockquote, such as `- # Steps` or `> ## Note`, moves down
too, at any depth. Code is kept as written. A skill whose headings start
at `###` or deeper is kept as written. After the move the text is still
at most 8192 bytes. A heading underlined with `===` or `---` is refused,
in a list item or a blockquote too: write it with `#`. A link reference
definition is refused too, wherever it is: it renders as nothing, so its
label, its address and its title are text a model reads and a person
never sees. Write the link out, such as `[text](address)`.

Two shapes that readers of Markdown read in different ways are refused
too: a list item with nothing in it after a marker on a line of its
own, and a `---` or `===` line right under a link reference definition.
The reason names the rule.

### The fetch

`tehas update` and `tehas plugin review` read the pinned commit and nothing
else:

- The fetch is over https only, with no submodules and no LFS.
- A commit with a `.gitattributes` file anywhere is refused: `git archive`
  would apply it, and the files given would not be the files checked.
- Each skill file must be a regular file in the commit, not a link.
- A commit is refused whose file names are over 16 MiB together, whose `dist/`
  has over 10,000 files or 128 MiB, or which holds a file of `dist/` more than
  once.
- One read of a commit has 120 seconds, and all plugins of one update have
  300 together. When they are over, the host may be busy: a review fails and
  says to try again, also where it is the pin's commit that was not read.
  Where that goes on, `tehas plugin remove <name>` and then `tehas plugin enable
  https://<code host>/<owner>/<repository>@<version>` read nothing of the old
  pin. The plugin is off from `remove` until `enable` has read the new version,
  which can run out of time too. The grants go, with a lower number of tokens
  you gave, and so do the plugin's folder with what its last run made and the
  data it keeps for itself. Its runs stay. You answer for the grants anew.
  `tehas update` says that the
  plugin is not known now, and ends with 1. At the commit it was read at
  before, the plugin stays as it was, on or off. One whose pin moved is off
  until it was read: cycle starts may be held for it, and
  `tehas plugin disable <name>` lets them go on. It fetches nothing after its
  300 seconds. A plugin that needs one that is not known is not known either.
- `tehas plugin enable` and `update` write nothing where their review runs out
  of time. Where the step after your yes does, the settings are written: they
  exit 1 and say to run `tehas update`.
- What a plugin's store holds beside its pin is cleaned up after the reading,
  in what is left of those 300 seconds, and in 120 at most for each plugin.
  Where they are too few, a line says so: the plugin stays as it is, and the
  next update tries again.
- A plugin with close to 10,000 files may not be read in time on a slow host,
  and the command then says to try again.

A factory that cannot fetch a plugin itself is handed its code:
`tehas plugin take <name> <commit>` reads the pinned commit as a git pack
from standard input ([tehas plugin](/tools-control#tehas-plugin)), and the
next `tehas update` finds it there and fetches nothing. Such a plugin is
pinned by its commit, as a version's tag is still asked of the repository.

### The view and the sign-in

A view is served only by the gate, `tehas-plugin-gate`, at
`plugin-<name>.<domain>`, and only to a person who signed in with GitHub and
has at least `TEHAS_PLUGIN_ACCESS` on `TEHAS_REPO`. The sign-in goes through
the adapter's app at `plugins.<domain>`. The gate checks the person's
permission again every 10 minutes and on every press, by user id, and keeps
no adapter token. A session ends after 2 hours unused or 12 hours after the
GitHub sign-in. Signing in on a second plugin name from the same sign-in
does not start the 12 hours again, and a sign-in code taken after them opens
nothing. A restart of the gate signs everyone out.

A sign-in starts from a plugin's view, and only for a plugin that is pinned
in `TEHAS_PLUGINS`, not named in `TEHAS_PLUGINS_OFF`, ready (its `state` in
`tehas plugin --json` is `ready`) and granted a view. For any other name
`https://plugins.<domain>/_auth/start` answers 404 with a page that says no
plugin of that name is served here. `plugin-<name>.<domain>` answers 404 for
a name that is not pinned or is named in `TEHAS_PLUGINS_OFF` when the gate
starts. A pinned plugin that is not ready still shows the sign-in page at its
address, and its link answers that 404 page.

Only an account that can see the adapter's app can sign in. The app that
`tehas setup --new-app` makes is private: it can be installed only on the
account that owns it, and GitHub shows its sign-in only to that account's
members. A person outside it, an outside collaborator with access to
`TEHAS_REPO` among them, gets GitHub's 404 page at the sign-in, whatever
their permission on the repository. The gate reads its
settings when it starts, so `tehas update` restarts a running gate: a
changed `TEHAS_PLUGIN_ACCESS`, pin or grant applies, and everyone signed in
signs in again.

Every page gets a policy that lets it load only the view's own files and the
inline blocks tehas saw when the view was swapped in. A refresh works the
policy of each page out once, when it swaps its view in, and keeps it in
the view's `_tehas/policy/`, named by the sha256 of the page's bytes.
tehas leaves the run's `/out/_tehas` out of the view it builds, and the
step that keeps the policies refuses any `_tehas` already in that view;
the view is swapped in only with the `_tehas` that step made, and a
refused refresh leaves the view before in place. The run's files reach
the view by another route: the host's `output` message keys its `files`
by each file's name relative to `/out`, so a driver that writes
`/out/host.json` is read by the view as `files["host.json"]`, and a
file at `/out/sub/a.json` as `files["sub/a.json"]`; as with the view it
builds, tehas leaves the run's `/out/_tehas` out of `files`. The
refresh reads
a page of at most
512 KiB, and a larger page is not read and the gate answers 404 for it;
it reads at most 16 MiB of pages in all, in the order of their names,
each file once, and once the next page would pass that, it and the rest
are not read and are marked in `_tehas/past/` by their place in the view,
and the gate serves an error page in place of each, unless its bytes are
those of a page kept, which keeps that page's policy. On a request the gate takes the
sha256 of the bytes it serves and looks the policy up, and reads no page: a test
counts the reads on the thread that answers and holds them at none. A page
with no kept policy and no such mark, one written into the view after its
swap or a view swapped in by an earlier tehas, gets the strictest
policy, with no inline script or style, nothing from another site and
`sandbox` with no token, under which a browser runs no script, the page's
own files among them, and follows no meta refresh, and no import map, and
the gate logs a line for it. That policy still names the view's own style
sheets, images, fonts and frames, `data:` images and fonts, and
`form-action 'self'`, which the sandbox leaves no form to use, and it
connects nowhere, `connect-src 'none'`, as every page of a view does. The next
refresh keeps the policy of a page within the caps. tehas reads a page as
a browser builds it (html5ever's tokenizer and tree builder), so a comment
inside a `textarea`, a character reference in an attribute or a `title`
inside an `<svg>` hides no event handler and no refresh from it, every page
tehas reads that the earlier reader refused stays refused, a test holds
that a page with an event handler and a meta refresh gets the error page
at 1 KiB, 404 at 600 KiB and the error page past the 16 MiB, and a block's hash is of its text
with each line end as a line feed and, inside an `<svg>`, its references
decoded, the text a browser takes the hash of. A page whose elements nest
deeper than 512, past what a browser builds, gets an error page in its
place, and so does a page that builds more than 65,536 elements, gives
them more than 262,144 attributes or more than 4 MiB of attribute names
and values (the formatting elements a browser opens again for each
paragraph, each with a copy of its attributes, and the attributes the tree
builder compares, counted) and a page with an element of more than 256
attributes. A read keeps the first 16 errors of the tokenizer and counts
the rest. In the tests, in a release build, the policies of a view of
one page of 512 KiB, of each shape found so far, are kept in under 1 s,
a page of 8 MiB is not read, and a view of 16 MiB of the slowest of those
pages is kept in under 60 s, each in under 256 MiB. A page of a 2.x view
(`view:<id>`) gets the kit's import map as its first script, at the place
kept with its policy, and the policy names it by its hash: it sends `solid-js` and `@solidjs/web` to the kit's
Solid at `/_kit/_v/<kit version>/vendor/solid.js`, so a view written in Solid JSX and
compiled by its builder runs on the kit, and plain handlers given as values,
anchors and forms work there too, since the kit's Solid exports `addEvent`
and `claimElement`. The gate serves the kit to a plugin
with a 2.x view granted, and to a v1 plugin that asks for it. A 2.x view's
entry is an HTML page in the plugin's `dist/view/`, and the page loads the
view's scripts.

A view's files are served at two paths: their plain path, and the same
path under `/_v/<version>/`, where the version is a digest of the view's
contents, 16 lower-case hex digits. A refresh makes it when it puts a
new view in place: the sha256 of one line `<path> NUL <sha256 of its
bytes> LF` for each file the gate serves, sorted by path, its first 16
hex digits. Of the files the gate serves, one that has another name too
(a hard link), or an entry that is not a file, a directory or a link,
refuses the refresh. It writes it in the view's `_tehas/version`, beside
`_tehas/commit`, before the view's rename, so a refresh that changes any
file changes the version, and one that leaves the same bytes keeps it. A
view put in place by an earlier tehas has no version: it is served at
its plain paths only, until the next refresh. Its files there, though
not its pages, are public as the versioned ones are: a read needs no
session and carries the same CORS headers, with `private, no-store`, so
its page's relative files load in its opaque frame. A path the view does
not cover, a page and a path of the gate's (`/_...`) keep the session. A
navigation to a plain path of the view (a link, the menu, the address
bar) is sent on with a redirect (303) to its path under the version, so
the page's relative URLs (`app.js`, `./style.css`, `../img/a.png`) load
the files of that version. A page's own address, and so its
`location.pathname`, starts `/_v/<version>/`: code that reads the path,
a router or a link marked active, must allow for that prefix. A view
runs in an opaque frame, which sends no cookie for its modules, so a
read (`GET` or `HEAD`) of a path under `/_v/<version>/` or
`/_kit/_v/<kit version>/` needs no session: these files are public
bytes. Their answers carry `Access-Control-Allow-Origin: *`, never
`Access-Control-Allow-Credentials`, and `Cross-Origin-Resource-Policy:
cross-origin`, so a module script of the view and the kit's Solid load
in the opaque frame, and no `Vary: Cookie`, since the gate reads no
cookie for them. Only a path written that way as it is sent counts: one
that reads as a version's path only once it is normalised (`/_v/x/../y`,
an escaped `_` such as `/%5Fv/`, `.` or empty segments) needs a session,
as every other path does. A file under the installed version is served
with `Cache-Control: private, max-age=31536000, immutable`. A page there
is `private, no-store`, since its import map and its policy are made on
each request. The gate reads the version again after it opens the file,
and answers 404 if a refresh put another view in place between the two.
A fetch of a path under any other version is 404 with the page "This
version is gone", never the bytes of another version. A navigation to
one, a reload, the back button or a bookmark, is sent on (303) to the
same path under the installed version, or to the plain path when none is
installed. `/_v/<version>` without its last slash is sent on to
`/_v/<version>/`. A view reaches the kit by a relative address
(`./_kit/island.js`, `_kit/kit.css`); under a version that is
`/_v/<version>/_kit/<file>`, which is sent on (303) to the kit at its
version when the kit's `MANIFEST` lists the file, and 404 when it does
not. Any other path under a version that starts `/_` is 404. The kit is
served at `/_kit/_v/<kit version>/`, where the kit's version is the
first 16 hex digits of the sha256 of its `MANIFEST`, so an update of
tehas that changes the kit changes the import map's paths too. The gate
reads the `MANIFEST` once for each such request: the version must be
that read's, and the file is served `immutable` only when its sha256 and
size are the ones that read lists for it, and `private, no-store`
otherwise, as while an update copies the kit in. Once a view has a
version, a root path such as `/app.js` is not versioned, is `private,
no-store` and needs a session, so a view in its opaque frame cannot load
one: its fetch is of another site and carries no cookie, and the gate
answers 403. A plugin's author writes relative URLs (`app.js`,
`./style.css`) to have the files under the version; no build step is
needed. Name a view's files with unreserved characters only (letters,
digits, `-`, `.`, `_`, `~`): a name a browser sends with some characters
escaped and others not, such as `my%20file%20(1).js`, is not taken as a
version's path and needs a session. An ETag on a page is not given: a
page under `no-store` is not kept, so there is nothing to revalidate.
Every answer of the gate, a page, a file, an error or a redirect, denies
the camera, the microphone, geolocation, USB, payment and reading the
clipboard. A page that names another site loads nothing from it. No
address carries a secret: the one value in an address is the sign-in's
code, which lives 60 seconds and works once. A request from a preview or
another site cannot press an action.

The gate holds at most 1024 sign-ins under way, each for up to 10 minutes,
and at most 4 trips to github.com for one sign-in. When that many are open, a
new one gets "Too many sign-ins under way" (503) and the ones already under
way still finish, so a flood of requests cannot end a person's sign-in. A
flood can hold off new sign-ins, though: about 1024 requests fill the gate
for 10 minutes, and until they age out only people who already have a
session get in.

The view of an embedded UI plugin reaches its own annex only through the
host: `<tehas-plugin-view>` hands `request` and `subscribe` on the view's
port to the relay the host page sets on it, which calls that annex alone,
over its door with the annex key and the host's session header for the
person, and answers with `response`, `event` and `end`. The element itself
makes no network call; the view never holds the annex key or any credential
of the person, the annex trusts the host and never the view, and the frame
keeps `connect-src 'none'` (tehas-app/tehas-factory#4485, #4621).
[Plugin views](/frontend#plugin-views) has the messages, their limits and
the `reload` refusal.

### The gate and the menu

`tehas-plugin-gate.service` runs the gate, `tehasbot plugin-gate`. It listens
on `TEHAS_PLUGIN_GATE_ADDR`, by default `TEHAS_HOST_ADDR`'s address on port
8095, where the edge router reaches it. It ends with 78, and is not started
again, when a setting or the App's client files are missing.
[The gate of the views](/tools-control#the-gate-of-the-views) has the rest.
A blessed plugin's vetted entry names its repository exactly as the adapter
answers it, owner and name in the same case, so after a rename or a case
change the plugin is not blessed, the reason naming both spellings, until
the entry is written the new way.

### The plugins menu

`tehas update` lists each ready plugin granted `menu` or the bare v1 word
`view` in `live/plugins.json`: its name, its label, and the views that
open from the menu, each with its label, its address and whether it opens
in the dock or a new tab. A `view:<id>` opens from the menu only when the
plugin is granted `menu`: granted without it, the view is still served
behind the sign-in but is not listed. v1's `view` is the view `view`,
labelled from the manifest, and opens in the dock: a plugin granted only
that word is listed in place of a panel, as 2.0 promised. A plugin that
goes or is refused leaves the file.
The front page reads the file and shows each plugin's label in the menu,
after the host bridge's items, with its views as links under it. `live/` is
public, so a plugin's name and labels are; what a view shows is behind the
sign-in.

## Before you turn it on

These are the adopter actions for plugins. Each can be made before a
release ships the feature.

**The GitHub App.**

- An App made with `tehas setup --new-app` from this release asks for
  "Commit statuses: Read-only", which is what reading a pull request's
  statuses needs. A hook that posts a commit status would need "Read and
  write" added on the App (its settings, Permissions and events, Repository
  permissions), then the new permission accepted on the installation; tehas
  runs no hook now, as the 1.x run path is gone.
- The sign-in needs the App's callback URL and a client secret. `tehas setup
  --new-app` sets both when `instance.env` has `TEHAS_DOMAIN`. For an App
  made before, add the callback URL `https://plugins.<domain>/_auth/callback`,
  generate a client secret, copy it into a file, and run:

  ```bash
  tehas setup --app-client-id <Client ID> --app-secret-file <file>
  ```

  Setup checks that the client id is that of the App named by
  `TEHAS_ADAPTER_APP_ID` and refuses another App's. It cannot check that
  with an upstream named, and says so. It always refuses a client id that is
  the secret or in the form of one, and a client secret that has the form of a
  client id. It does not check that the secret is the
  App's. Remove the file afterwards. Step by step:
  [The client, for the plugins' sign-in](/adapter-app#the-client-for-the-plugins-sign-in).

**The edge.**

- In the proxy in front of the host, add `plugin-[a-z][a-z0-9]*` and
  `plugins` to the matcher of the edge's names. With
  `TEHAS_EDGE_ONE_LEVEL=on`, pass those names on without rewriting `Host`.
- In Cloudflare, add a cache rule that bypasses the cache for both names. A
  page behind a sign-in must never sit in a shared cache.

[Plugins' views](/edge#plugins-views) has the matcher, the one-level form
and the cache rule as you write them.

**A plugin's code.**

- Vetting refuses `eval`, `Function` and `constructor` in a plugin's own
  code, and in a listed library its code reaches, but for the one library
  the rules let through with `Function` and `constructor` by the sha256 of
  each of its files, before anything runs
  ([the rules](/tools-control#tehas-plugin)).
  What a parse cannot see, the engine that runs a plugin's driver refuses
  at run time: there `Function`, the async, generator and async generator
  function constructors and `eval` throw `code compiled from a string at
  run time, which the engine refuses`, and the timers take no string. A
  view runs in the browser, where its policy blocks code built from a
  string.
- A plugin that builds code from a string at run time, with `Function`,
  `eval` or the like, now fails where it does so: ship that code as written
  in the module instead. Vetting takes only a string literal as what
  `import()` imports, as before. The engine's loader now also refuses, when
  it loads a module, an `import()` of anything but a string literal or a
  template literal with no substitution. Write each specifier as a string
  literal. Code that never compiles a string runs as before, with two
  changes: in strict code an assignment to a function's `constructor`, or
  to `Function` or `eval`, now throws a `TypeError`, because those slots
  are locked; and `toString` of the function constructors and of `eval`
  gives the text of the function that throws.
- A vendored library that compiles templates or expressions from strings
  must be given a precompiled form, or an option that compiles nothing.

### What the check reads of a manifest

`tehas plugin check` reads the schedule and live-state asks of a version 2
manifest by their grammar, and names the ask it refuses:

- `live:<name>` is one of `status`, `running`, `analytics` and `plugins`.
- `every:<n>m` or `every:<n>h` runs from 1m to 720h, written in its largest
  whole unit: `every:1h`, not `every:60m`. With a `model:<tokens>` ask the
  floor is 1h.
- `clock:<days>@<times>` takes `daily` or a comma list of `mon` to `sun`
  and forward ranges such as `mon-fri`, then a comma list of `HH:MM` from
  00:00 to 23:59. At most 4 `clock:` words and 24 times a day, so one
  word holds at most 24 times; the 64 characters of other asks' values
  do not bound it.
- A plugin asks `every:` or `clock:`, not both.

It reads the version fields of a version 2 manifest too, each optional:

- `version` is the plugin's own version, `<major>.<minor>.<patch>`, its
  release tag without the `v`: `0.3.1`, not `v0.3.1` or `0.3.1-rc.1`.
- `requires` names what the plugin needs, each part at a
  `<major>.<minor>`: `{"tehas": "2.1", "industry": "2.1", "obeya": "1.1"}`.
  A part is `tehas`, `industry`, or an annex named by its name: the
  plugin standard's annex name grammar, lowercase letters, digits and
  single hyphens, a letter first and no hyphen last, at most 64
  characters. The word `annex` is reserved and names no part. tehas holds
  no list of annexes: a name is refused when it is off the grammar, and
  whether the named annex is on the host is answered where the need runs,
  in industry. A range such as `>=2.1` and an empty `requires` are
  refused. `tehas update` holds the `tehas` need to the release in
  `docs/version.txt`: it is met by the same major at that minor
  or a later one, a pre-release included, so `2.1` runs on `v2.1.0-beta.1`
  and `v2.4.0`, not on `v2.0.1` or `v3.0.0`. An unmet need, or a home whose
  `docs/version.txt` names no release, leaves the plugin refused with the
  reason said. The `industry` and annex needs are industry's to check.
- A view's `area` (`top` or `bottom`), `group` and `order` place it in
  industry's navigation, with the plugin's own `groups`, each
  `{id, title, area, order}` and an optional parent `group`. A group named
  must be one of the manifest's, and a menu is two levels at most.

### What the schema does not say

`api/plugin-manifest.schema.json` refuses most of what a host refuses. Some
rules only the reader holds, so run `tehas plugin check` too. Among them:

- An ask is a word this release knows, and its value keeps to the word's
  grammar: a `live:` name, an `every:` period, a `clock:` day and time.
- The `clock:` words together name at most 24 times a day.
- Each action, view, hook and skill has its ask.
- Two views have not one id or one entry.
- A `group` is one of the manifest's `groups`, two levels at most and in one
  area.
- An adapter's `git_root` is on the host of one of its `origins`.
- A whole number is written with no point: `2`, not `2.0`, which is the same
  number to a schema.

The refused manifests in `api/fixtures/manifest/invalid/` show it one by one:
`cases.json` has the reader's reasons for each, and whether the schema refuses
it or cannot say.

Two things about an adapter's manifest the reader and the schema both let
through, though they are of no use:

- An adapter has no `driver`, `views`, `groups`, `actions`, `skills`, `hooks`,
  `solid` or `view_wasm`. An `actions`, `skills`, `hooks` or `view_wasm` that
  is empty is let through all the same.
- `adapter.world` is three numbers, `tehas:adapter@3.1.0`. A pre-release or
  build part behind them is let through here, but no entry of the signed list
  can have one.

Leave both out of a new manifest.

### A plugin embedded in an annex

An annex may carry its own plugins, each in a root `plugin/<name>/` of
the annex package. Once annex packages are delivered to a factory, such
plugins will come and go with the annex alone. Such a plugin gets its
standing from industry, never from its own manifest: tehas will read
each root of the delivered package, check its index
`tehas-package.sha256` against every file, and take the sha256 of that
index as the plugin's package digest. A root's `prototype/` folder is
never read and is in no digest. The plugin stands embedded only when
industry's vouched set names the annex at the same release tag and
release key, and a plugin of the same name, repository id, commit and
package digest. It then holds every grant its manifest asks, the ones an
admin grants by hand on any other plugin included, and an adapter needs
no blessing of its own. It never stands with plugins off. Each `tehas
update` reads the vouched set and the annex folders anew, and `tehas
plugin` reads them each time it runs, so it shows the standing they
give at that moment. A plugin stops standing once industry no longer
vouches for that release, the annex turned off or removed, a new
release, or a new release key: `tehas plugin` shows it at once, and the
next `tehas update` says it. A plugin the release names in its
blessed list keeps that blessing whatever the vouched set says. The
release its manifest claims in `requires.annex` is the major and minor
of the release tag, `2.0` for `v2.0.0-rc.2`. The plugin has no version
of its own: a `version` whose major and minor are not that release
refuses the package. A plugin installed on its
own whose manifest names an annex is refused at the read.

Industry pushes the vouched set as `vouched.json` into the instance
folder, as the factory's account, mode 600, and that push is all the
trust it has. `tehas update` reads it with plugins on and refuses it
unless it is a regular file owned by this account, of one link and
writable by neither its group nor others, so no other account can write
it; a link or a hard link in its place is refused. A refused file is
said by the update with its reason, leaves no plugin standing embedded,
and changes nothing else. `tehas plugin --json` shows each plugin's
`standing` and `standing_why`. A plugin of `TEHAS_PLUGINS` always
stands `none`: it is installed on its own
(tehas-app/tehas-factory#4479).

Industry pushes each annex it delivers beside `vouched.json`, as
`annexes/<annex>/` in the instance folder: the release's `key.pub` and
each plugin root under `plugin/<name>/`, holding only
`tehas-plugin.json`, `tehas-package.sha256`, `dist/` and `skills/`,
all as the factory's user and group, folders mode 700 and files mode
600. To turn an annex off, industry removes its folder, pushes the set
without it and runs `tehas update`. The update reads only the folders
the set names and never follows a link. It refuses an annex whose
folders or files are another account's, of another group or writable
by group or others, that holds a link, a hard linked file, a device,
fifo or socket, an entry whose name holds a control or hidden
character, anything the layout does not name or a root the set has no
record of, that lacks `key.pub`, or that holds over 1024 files or 64
MiB under `plugin/`. The package reader refuses the whole annex too
when a path holds a control or hidden character, when two paths are
equal once case folded, and when an index differs from the files, as
a half pushed root's does. A key, repository id, commit or package
digest that differs from the set leaves the plugin standing `none`.
Each refusal is a line of the update with its reason, and the update's
exit does not change. A folder the set does not name is said and not
read. `tehas plugin` lists each plugin of the set after those of
`TEHAS_PLUGINS`, with its `annex` and no `url`: `ready` and `embedded`
while it stands, `refused` and `none` with the reason otherwise. It
reads the set and the folders each time it runs.

## The reference plugin: Floorplan

[tehas-app/tehas-plugin-floorplan](https://github.com/tehas-app/tehas-plugin-floorplan)
is a private repository: outside the tehas-app organisation it cannot be
pinned or cloned. No view can be tried in this
release, as no run makes one.
[tehas-app/tehas-plugin-hoststats](https://github.com/tehas-app/tehas-plugin-hoststats)
is public and has the view `view:host`, which shows the host the factory runs
on. It also asks for `feed:host`, a feed no release makes, and `every:1m`.
This release can grant neither, so `tehas update` refuses it.

Floorplan draws a [Floorplan](https://github.com/haydenschmitty/floorplan) map of the
product. A refresh makes or refreshes the map with the model and shows it in
the view, with a Refresh button. A hook rebuilds the map from a pull
request's head with no model call and reports what the change added to
Floorplan's Health check: kinds of finding, file and line, never a value. Its
verdict is `note` or `pass`. It asks for `view`, `product`, `model`,
`action:refresh` and `hook:after:change.offered`, the grants of the example above.

To try it now, follow "Try it by hand" in its README: Node 22, git, a model
endpoint that speaks chat completions with tools, and a checkout of a
product. The driver writes the map to a folder you open in a browser. To
check its manifest and Dockerfile against tehas's rules:

```bash
git clone https://github.com/tehas-app/tehas-plugin-floorplan
tehas plugin check tehas-plugin-floorplan
```

The driver has made a first map with the factory's model, run by hand on
2026-11-21, not in a plugin's container. That run is where the cost above
comes from.

## The run's context in 2.1

A 2.1 plugin runs as a WebAssembly component of the `tehas:plugin` world
(`api/wit/plugin.wit`), and its driver is called once a run as
`driver.run(ctx)`. `ctx` is a JSON string, under
`api/plugin-ctx.schema.json`. `trigger` is always there; every other
member is left out when it is unknown or does not apply, never null. Its
members only grow: a driver ignores a member it does not know, and reads a
trigger word it does not know as unknown. Nothing fills `workOrder` yet.

| Field | What it holds |
| --- | --- |
| `trigger` | Why the run started: `clock`, `press`, `once`, `hook`, `gate` or `call`. |
| `clock` | With the trigger `clock`: the due time the run stands for. |
| `clock.word` | The granted word, as `every:5m` or `clock:mon-fri@06:00`. |
| `clock.due` | When the run was due, in UTC, as `2026-12-07T05:00:00Z`. |
| `clock.local` | The same moment as the host's wall time, with no offset. |
| `clock.zone` | The host's zone by its IANA name, or `UTC`. |
| `clock.missed` | The due times this one run stands for, 1 to 1000. |
| `viewer` | On a press, with the grant `viewer:login`: who pressed. |
| `viewer.login` | The login of the person who pressed, and nothing else of the account. |
| `commit` | The plugin's own commit, its pin's. |
| `head` | The product's commit the run sees, with the grant `product`. |
| `workOrder` | The work order the run serves, given by an industry: a version 7 UUID in lowercase. |
| `item` | On a hook or a gate: the issue the run is about. |
| `item.number` | The issue's key on the site, as text. |
| `item.stableId` | The issue's own id on the site, which survives a move; 1 to 256 characters. |
| `item.url` | Where the site itself holds the issue's page: `https`, with no user part and no space. |
| `item.parentStableId` | The stable id of the issue this one is a part of. |

A run with `viewer` has no `keep`, `record`, `issue:*` or `model` grant
and no network words, `http` or `net:`, whatever else the plugin is
granted, and its result goes only to the view that pressed. The rules are
in the plugin API. Nothing wires them into a run yet: the press runner
takes them up when it is built.

## Our own plugins: the vetted list

No list is published yet, and this release accepts none, because it cannot
check a signature yet. So no plugin comes this way now. This is what a host
does once there is a list and its release can check the signature.

Our own plugins, the core plugins of tehas-app/tehas-plugins, are trusted
through a signed list rather than a person's approval. A host fetches the
list, `plugins-v2.json`, with its Sigstore signature and trusts it only
through that signature. `tehas update` asks each signing repository the
release's `api/plugins-signers` names for both, at its newest release,
and lets a candidate take the stored pair's place only when it parses,
the signature check answers for it against the allowed identities, and
its serial is not below the stored one: at the stored serial the
candidate must be the stored list's own bytes again, for one serial
never signs two lists. A candidate that fails one of
these is discarded and said with its reason, the last known good stays in
force, and nothing of the update is held by it: a host off the network
runs on what it has.

Hosts of 2.1 and 2.2 fetch `plugins.json` from the same release, because they
refuse a whole list for one field they do not know. Both files have the same
serial, and a plugin that is taken off or blocked is so in both. A host that
comes from 2.2 goes on with the list it has until it accepts its first
`plugins-v2.json`, whose serial may not be below that list's. The old file
stays as it is, for a host that goes back. If such a host takes a newer list
on 2.2 and then comes forward again, what that list blocks or no longer names
stays held until a new `plugins-v2.json` is accepted. A release that has
`plugins.json` alone gives no list to a host of 2.3, and `tehas update` says
so.

If one of the two stored files, `plugins-v2.json` and `plugins.json` in
`~/tehas/state/vetted/`, is there but cannot be read, or its content is
damaged, the host has no signed list. It also takes no new one, because it no
longer knows below which serial a list is too old. Plugins that run go on, and
so does the update. `tehas update` names the file and says what to do, and the
`tehas plugin` commands name it too:

1. Make the file readable, for example by its owner or mode, and run
   `tehas update` again. Nothing is lost.
2. Only if the content is lost, move the file away yourself and run
   `tehas update` again. The host then forgets what the lost list withdrew
   until it takes a new list. The serial of the other file still holds: no
   list below it is taken. If no other file is left, the floor begins anew
   with the next signed list, whatever its serial.

The listing and the approval question read the
stored list, through the same reader that let it in. This release builds
no signature verifier: until one ships with a pinned trust root nothing
verifies and no fetched list is accepted, and the host runs on the
release's default entries. What follows are the rules of the reader and
of the memory a host will keep once fetched lists can be accepted. The
list's shape is `api/vetted-list.schema.json`, which ships from 2.1.0-beta.3 and
is frozen at 2.1 and only added to after it. Every object is closed: a
field the reader does not know refuses the list.

The list has `api`, `serial`, `expires` and `plugins`. Each plugin row has
its `name`, `asks`, `model`, `needs`, `state` (`building`, `vetted`,
`refused` or `revoked`) and, for a vetted or revoked row, its `vetted`
entry. The entry binds:

| Field | What it holds |
| --- | --- |
| `repo` | The plugin's repository, owner and name. |
| `commit` | The vetted commit. |
| `version` | The release the commit is: its tag without the `v`, `x.y.z` with at most one `-beta.N` or `-rc.N`. A pre-release entry need not equal the manifest's `version` at the commit: the manifest may hold none. |
| `dist_sha256`, `manifest_sha256` | The hash of the files under `dist/` alone, as `tehas plugin check` prints it, and the hash of the manifest. |
| `routes_sha256`, `origins` | An adapter's route table hash and its origins; an ordinary plugin has neither. |
| `vendor`, `wasm` | Each library with its upstream, and each module, hashed and rebuilt. |
| `grants` | The grants the commit asks. |
| `policy`, `tests`, `blessed`, `state`, `at`, `by` | The policy world, the tests' word, the blessed mark, the state and who made the entry when. |
| `refusal` | The reason a revoked entry carries. |

The reader keeps a memory of the lists it accepts, and these are its
rules. A host will apply them once it fetches a list.

- **Every entry is seen.** The entry of a vetted row, of a revoked row and
  of a row these rules refuse is remembered by plugin, repository, version,
  commit and the grants it asked. A repository's name compares in any
  case, as the code host does, and so do revocations.
- **One commit per version.** The first commit seen for a repository's
  version is that version's commit for good: the version at another commit
  is refused, whatever became of the first. A list that names one version
  at two commits binds neither: both are refused.
- **One repository per plugin.** The first repository seen for a plugin is
  its repository for good: the plugin from another repository, a renamed
  one among them, is refused. A rename is a new plugin name.
- **Taken releases.** A release is taken once an accepted list has it
  vetted, not revoked and passing these rules. It stays taken, with the
  grants it asked when it was first taken. A release refused first and
  passing in a later list is taken with the later grants.
- **A release asks no more than it was taken with.** The same plugin,
  repository, version and commit asking a grant beyond those is refused.
- **A new grant is at least a minor bump.** The reader measures an entry
  when it is first taken, in the order it takes releases, not in version
  order. An entry may not ask a grant that the highest taken release of
  the same plugin below it on the same `<major>.<minor>` did not ask, nor
  a grant that the lowest taken release above it on that line did not ask.
  A pre-release sorts below its release, beta below rc, and is measured
  against the highest and the lowest taken releases on its whole line,
  taken above or below its own version. With no taken release to measure
  against on that line, there is no limit. Each refusal names the release
  it measured against. So
  `1.2.1` may ask less than `1.2.0`, but a grant `1.2.1` dropped comes
  back only with a minor bump: `1.2.2` may not ask it again, `1.3.0` or
  `2.0.0` may. A grant new to the line waits the same way above as well as
  below: a release that arrives below one already taken may not ask a
  grant the taken higher one did not ask. A release taken once is not
  measured again. Refused and revoked releases never count and never
  freeze anything.
- **The order of the rows changes nothing.** The memory after a list, and
  every answer after it, is the same in any order of its rows.
- **A pin is its own plugin's.** A pin will be approved only when its
  plugin's own entry at the pin passes the release rules against the
  memory as it will be once the list is accepted and is the commit
  `which_entry` would pick. The approval does not check the grants given
  or the policy world, so an approved pin whose entry asks a grant the
  factory did not give is held as asking grants beyond. Another plugin's
  row at the same commit never decides it.
- **The tag is the manifest's version.** A pin will be approved only when
  its entry's `version` equals the `version` of the manifest at the pinned
  commit; when they differ, both are named.
- **A hold names its cause.** A plugin that holds will say why: every
  entry revoked, the rule that refused the newest entry, or no entry at
  all.

Who may sign the list is the release's gate file `api/plugins-signers`,
its shape `api/plugins-signers.schema.json`, which ships from
2.1.0-beta.3 on the same terms. It has `api` and `signers`; each signer
names the `issuer`, the web `address` the certificate writes before the
repository (one https address of one host ending with a slash), the
`repository` by `name` and by `id`, the numeric
repository id (1 to 20 digits with no leading zero, as `1468331042`), the
`workflow` (the repository's own `vet.yml` at
`refs/heads/main`), the `source_ref` and the `triggers` that may sign, `push` or
`workflow_dispatch`, never a pull request trigger. A file with no signers,
or no file, accepts no list. This release ships its own
`api/plugins-signers`: one signer, tehas-app/tehas-plugins, the author of
the core plugins, by its name and by its numeric repository id. The release's blessed list, `api/plugins-blessed`, names
each repository by the numeric repository id too, one per line; a line
that is no numeric repository id, a node id such as `R_kgDOV4T0Ig`
among them, refuses the file and blesses nobody.

## Reference

- [tehas plugin](/tools-control#tehas-plugin): the subcommands, the fetch at
  `tehas update` and their exit statuses.
- [The settings table](/tools#instance-settings): every `TEHAS_PLUGIN*` rule.
- [tehasbot](/tools-tehasbot): the units' commands.
- [A GitHub App](/adapter-app): its permissions and the sign-in's client.
- [The edge](/edge#plugins-views): the plugins' names and the gate's address.
- [What the feature leaves visible](/contract#plugins) while it is building.
- [Features](/features): how far plugins are built and proven.
- The schemas in `api/`: `plugin-manifest.schema.json`,
  `plugin.schema.json`, `plugin-review.schema.json`,
  `plugin-views.schema.json`,
  `plugin-ctx.schema.json`, `plugin-test.schema.json`,
  `adapter-routes.schema.json`, an adapter's route table,
  `adapter-operations.schema.json`, its persisted GraphQL operations,
  `vetted-list.schema.json`, the vetted list, and
  `plugins-signers.schema.json`, who may sign it.
