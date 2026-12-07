---
title: Plugins
description: "Programs from pinned git repositories that add a view and a check to a factory: how to set one up and run it, what each capability lets it do, and what no grant gives."
---

# Plugins

A plugin is a program from a git repository, pinned by commit, that adds a
view to the factory's dashboard and may report on the pull requests a cycle
leaves. It runs on the factory's host, in a container of its own, outside
every cycle. It gets nothing a person did not grant, by name, for that
commit.

## Not in a release yet

`plugins` is a feature still being built. A release refuses
`TEHAS_PLUGIN=on`, and any line of the other `TEHAS_PLUGIN*` settings, with
exit 78. `tehas plugin` exits 78 too, except `tehas plugin check`. No release
installs the runner, the gate or their units, and no plugin is fetched, built
or run on a host. [Features](/features) says how far each part is built and
what has been seen working.

What this means for you now:

- There is nothing to turn on. Leave every `TEHAS_PLUGIN*` line out of
  `instance.env`.
- A plugin's author can check a folder on any machine with
  `tehas plugin check <dir>` ([tehas plugin](/tools-control#tehas-plugin)):
  its manifest, and its `dist/` by the rules that vet the code before it
  runs.
- You can try the reference plugin's driver by hand, outside tehas:
  [The reference plugin](#the-reference-plugin-floorplan).
- The GitHub App and edge changes in [Before you turn it
  on](#before-you-turn-it-on) can be made ahead.

The rest of this page says how a host works with the feature on, as the code
of this release does it. The design is the plugin specification,
[docs/specs/2026-11-21-plugins-1.0.0.md](https://github.com/tehas-app/tehas-factory/blob/main/docs/specs/2026-11-21-plugins-1.0.0.md),
at revision 1.3.4. This release builds part of its v1.

## Setting one up

A plugin takes two lines of `instance.env`, its pin and its grants, and
`TEHAS_PLUGIN=on`. For the reference plugin:

```
TEHAS_PLUGIN=on
TEHAS_PLUGINS="floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@<commit>"
TEHAS_PLUGIN_GRANTS_FLOORPLAN="<commit> view product model:15000000 action:refresh hook:after:change.offered"
TEHAS_PLUGIN_ACCESS=write
TEHAS_PLUGIN_MODEL_DAY=20000000
```

`<commit>` is the whole commit, 40 lower-case hex digits, the same in both
lines. [The settings table](/tools#instance-settings) has every rule of
each setting.

1. **Pin it.** Add `<name>=<url>@<commit>` to `TEHAS_PLUGINS`: at most four
   plugins, each an `https://` address. A private repository works only when
   the factory's GitHub App is installed on it.
2. **Read what it asks.** `tehas plugin review <name>` fetches the pin and
   prints each ask with the line of [the capability
   table](#what-each-capability-gives), the Dockerfile's base images, whether
   the model runs on this host or another, the hash of `dist/` with what its
   rules refuse, what changed since the pin and the grants line to write. It writes nothing but the fetched objects and the
   base images it pulls.
3. **Grant it.** Write `TEHAS_PLUGIN_GRANTS_<NAME>`, the name in upper case:
   the commit, then the grants. A grant the manifest does not ask for gives
   nothing. An ask that is not granted refuses the plugin.
4. **Say who sees the view.** `view` and `action:` need `TEHAS_DOMAIN` and
   `TEHAS_PLUGIN_ACCESS`, the least permission on `TEHAS_REPO` that lets a
   person in: `read`, `triage`, `write`, `maintain` or `admin`. A custom
   role counts as `read` at most, whatever it allows, as it does for the
   dispatcher. On a public repository every GitHub account has `read`, so
   the gate lets no one in with `read` or `triage` while the repository is
   public.
5. **Bound it.** `TEHAS_PLUGIN_LIMITS` is the most one run may have, by
   default `memory=2 cpus=2 disk=4` (GiB, cpus, GiB). `model:<tokens>` is
   the most one run may spend, and `TEHAS_PLUGIN_MODEL_DAY` the most all
   plugins spend in a day, by default 5000000.
6. **Build it.** `tehas update` fetches the pin, checks the manifest, the
   skills, the Dockerfile and `dist/` ([the rules](/tools-control#tehas-plugin)),
   pulls the base images by digest and builds the image. A plugin that breaks a rule is refused and left off; the rest of the
   update goes on, and it exits 1 at the end. `tehas plugin` shows each
   plugin's state: `unbuilt`, `building`, `ready`, or `refused` with why.

A new commit grants nothing until both lines name it again. Run `tehas
plugin review <name> <commit>` on it first: it says what changed since the
pin. A grant taken away applies at the next `tehas update`. A plugin taken
out of `TEHAS_PLUGINS` loses its images, its view, its menu entry and its
directory at the next update; its rows in the state store stay.

### What the model costs

A first map is expensive. The reference driver's first map of an 846-file
repository, with the factory's model (qwen3.8-flash-next), took about 10M
tokens, 499 model requests and 78 minutes. That is why the example grants
`model:15000000` a run and raises `TEHAS_PLUGIN_MODEL_DAY` to 20000000: the
default of 5000000 a day stops a first map of a repository that size. A
later refresh reads only the files that changed and should cost far less;
that is not measured yet.

The plugins share the model's endpoint with the cycles. A run sends one
request at a time, so a plugin slows the cycles down but does not take their
slots.

## What a run gets

Every run, whatever is granted:

- One container of the plugin's image, by image id, as uid 10001, with a
  read-only root, every capability dropped and no new privileges.
- No network at all (`--network none`).
- Memory and cpus bounded by `TEHAS_PLUGIN_LIMITS`, at most 512
  processes, in `tehas.slice`, so a run counts in the room cycles are admitted by
  ([Limits that hold work back](/operating#limits-that-hold-work-back)).
- `/work` and `/out`, new for the run, and `/state`, which a refresh keeps
  for the next one and a hook reads only. All three are Docker volumes. Past
  `disk` the run fails; a `/state` past it is emptied and the plugin waits
  for `tehas plugin run`.
- `/run/context.json`: the kind of run, the plugin's commit, and what its
  grants make of it. A hook a cycle asked for has the envelope of its
  event, `change.offered`, as `event`. Nothing about a person.
- `docker kill` at the manifest's timeout.

No grant gives, in any version: a GitHub token or the App's key, the Docker
socket, an SSH key or agent, anything of `~/.config/tehas` or of `~/tehas`
past its own mounts, the host's network, a write to the product, GitHub, the
state store or another plugin's files, `--privileged`, a device or a host
path. A plugin never runs in a cycle's container, and a cycle's container is
given nothing new for it.

What a run leaves is read as a tar stream, never as a path on the host:
regular files and directories only, at most 5000 entries and 256 MiB. A link
or anything else fails the run and keeps the last good view.

### What each capability gives

`tehas plugin review <name>` prints, for each capability a plugin asks for,
the line of this table. Read it before you write the grant.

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

A skill is a Markdown file under `skills/`, at most 8192 bytes. It opens
with a frontmatter that says the line a chat shows for it and the chats it
shows in:

```
---
description: Interview the person, one question at a time
chats: [obeya, wizard]
---
```

- Each line is `key: value`, with a space after the colon. `key:value`
  is not read as a key.
- `description` is one line of at most 120 characters, not blank. Quote it
  with `"` or `'` when it holds `: ` or ` #`, starts with a YAML sign such
  as `-`, `[`, `{`, `>`, `|`, `*`, `&`, `!`, `#` or `?`, or ends with `:`.
  A quoted value holds no backslash and no inner quote of its own kind.
  Quote a value YAML reads as a null, a bool, a number or a date, such
  as `~`, `null`, `yes`, `off`, `123`, `+.inf`, `1:30` or `2026-11-30`:
  plain, it is refused.
- `chats` lists `obeya`, `wizard`, `assistant` or `plugin`, each once,
  with no empty item. A skill with no `chats` shows in no chat; the plugin
  is not refused. An empty list, `chats: []`, is refused.
- `description` holds no HTML, by the same rule as the text below: a
  `<` with a letter, `/`, `!` or `?` right after it is refused.
- Any other key, a missing `description`, or an unknown chat refuses the
  plugin at `tehas update`, and the reason names the field.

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

### The build

The image is built at `tehas update` from the pinned commit and nothing
else:

- The fetch is over https only, with no submodules and no LFS.
- The build context is `git archive` of the commit: no `.git`, no file
  outside it. A commit with a `.gitattributes` file anywhere is refused:
  `git archive` would apply it, and the files built would not be the files
  checked.
- The Dockerfile and each skill file must be regular files in the commit,
  not links.
- Every `FROM` names an image by `@sha256:` digest, except an earlier stage
  and `scratch`. No `# syntax=` line, no `ADD` of a URL, and `COPY --from`
  names a stage of the file. No `RUN --mount` of a cache, an SSH agent or a
  secret: a cache is shared by every build on the host. A line that breaks a
  rule refuses the plugin and is named.
- A base image with an `ONBUILD` trigger is refused: its steps would run
  outside these rules.
- The build runs with BuildKit and `--network none`. A plugin that needs
  packages carries them in its repository.

### The view and the sign-in

A view is served only by the gate, `tehas-plugin-gate`, at
`plugin-<name>.<domain>`, and only to a person who signed in with GitHub and
has at least `TEHAS_PLUGIN_ACCESS` on `TEHAS_REPO`. The sign-in goes through
the factory's GitHub App at `plugins.<domain>`. The gate checks the person's
permission again every 10 minutes and on every press, by user id, and keeps
no GitHub token. A session ends after 2 hours unused or 12 hours after the
GitHub sign-in. Signing in on a second plugin name from the same sign-in
does not start the 12 hours again, and a sign-in code taken after them opens
nothing. A restart of the gate signs everyone out. The gate reads its
settings when it starts, so `tehas update` restarts a running gate: a
changed `TEHAS_PLUGIN_ACCESS`, pin or grant applies, and everyone signed in
signs in again.

Every page gets a policy that lets it load only the view's own files and the
inline blocks tehas saw when the view was swapped in. A refresh works the
policy of each page out once, when it swaps its view in, and keeps it in
the view's `_tehas/policy/`, named by the sha256 of the page's bytes; what
the run left in `_tehas/` is removed first. It reads a page of at most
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
`connect-src 'self'` and `form-action 'self'`, which the sandbox leaves
nothing to use: no script to connect and no form to send. The next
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
Solid at `/_kit/vendor/solid.js`, so a view written in Solid JSX and
compiled by its builder runs on the kit. The gate serves the kit to a plugin
with a 2.x view granted, and to a v1 plugin that asks for it. Every answer of the
gate, a page, a file, an error or a redirect, denies the camera, the
microphone, geolocation, USB, payment and reading the clipboard. A page that
names another site loads nothing from it. No address carries a secret: the
one value in an address is the sign-in's code, which lives 60 seconds and
works once. A request from a preview or another site cannot press an action.

The gate holds at most 1024 sign-ins under way, each for up to 10 minutes,
and at most 4 trips to GitHub for one sign-in. When that many are open, a
new one gets "Too many sign-ins under way" (503) and the ones already under
way still finish, so a flood of requests cannot end a person's sign-in. A
flood can hold off new sign-ins, though: about 1024 requests fill the gate
for 10 minutes, and until they age out only people who already have a
session get in.

### The model

A plugin never holds the model's key and never reaches the endpoint. With
`model:<tokens>` granted, a refresh gets a unix socket made for that run,
`/run/tehas/model.sock`, which answers chat completions for one model id.
Each request's tokens are held against the run's grant and the day's total
before it is sent, and a request that would pass either is refused unsent.
The socket checks the request's fields, passes it to the main endpoint of
the product model's provider in `models.json`, and keeps counts, not bodies.
A hook gets no model.

## Running

A refresh makes the view. A hook reports on a pull request.

- **When the default branch moves.** `tehas-plugin.timer` runs `tehasbot
  plugin tick` every 10 minutes. It asks for a refresh of each ready plugin
  whose last refresh began at another head, from the head the poll already
  fetched. It starts nothing while the factory is paused, drained, read-only,
  or while `tehas update` runs. A failed refresh is not tried again at the
  same head.
- **On demand.** `tehas plugin run <name>`, or a press of the view's button.
  One refresh of a plugin runs at a time.
- **After a cycle.** A cycle that offers a change, its event
  `change.offered`, asks each ready plugin granted `hook:after:change.offered` for a
  hook on the pull request while it is open, and waits for none. A hook holds no slot, lock or label. By hand: `tehas plugin
  hook <name> <pr>`.
- **What it said.** `tehas plugin log <name>` prints the last refresh's log,
  and `--hook <pr>` the last hook's on that pull request. Each control
  character but newline and tab is printed as U+FFFD, so a plugin's output
  sends no escape sequence to your terminal.

The runs, the tick and why it did nothing are logged in
`~/tehas/logs/plugins.log`. [tehas plugin](/tools-control#tehas-plugin) has
the units, the exit statuses and the order hooks run in.

### What a hook posts

One commit status on the head the hook read, and nothing else: never a
comment.

| | |
| --- | --- |
| Context | `tehas/plugin/<name>` |
| State | `success` for a `pass` or `note` verdict; `error` when the hook failed, ran out of time or left a verdict that breaks its schema |
| Description | The verdict's summary, cleaned (check boxes, markers and `@` mentions disarmed, secret-looking text masked) and cut at 140 characters |
| Link | With `view` granted, `https://plugin-<name>.<domain>/_hooks/<pr>`: the findings, behind the sign-in |

A hook never fails a status, so a plugin's status made a required check
fails only on `error`. A head that moved while the hook ran gets the status
on the commit the hook read, then a new hook on the new head. When GitHub
refuses the status, `tehas plugin` says "the status could not be written"
until one is written. The tick removes a hook's findings when its head is in
the default branch, or after 30 days.

### The gate and the menu

`tehas-plugin-gate.service` runs the gate, `tehasbot plugin-gate`. It listens
on `TEHAS_PLUGIN_GATE_ADDR`, by default `TEHAS_HOST_ADDR`'s address on port
8095, where the edge router reaches it. It ends with 78, and is not started
again, when a setting or the App's client files are missing.
[The gate of the views](/tools-control#the-gate-of-the-views) has the rest.

### The plugins menu

`tehas update` lists each ready plugin with a view granted in
`live/plugins.json`: its name, its label, and each of its views it is
granted, with the view's label, its address and whether it opens in the dock
or a new tab. v1's `view` is the view `view`, labelled from the manifest,
and opens in the dock. A plugin that goes or is refused leaves the file.
The front page reads the file and shows each plugin's label in the menu,
after the host bridge's items, with its views as links under it. `live/` is
public, so a plugin's name and labels are; what a view shows is behind the
sign-in.

## Before you turn it on

These are the adopter actions for plugins. Each can be made before a
release ships the feature.

**The GitHub App.**

- Give the App "Commit statuses: Read and write" (its settings, Permissions
  and events, Repository permissions), then accept the new permission on the
  installation. Without it a hook runs but its status is not written. An App
  made with `tehas setup --new-app` from this release asks for it.
- The sign-in needs the App's callback URL and a client secret. `tehas setup
  --new-app` sets both when `instance.env` has `TEHAS_DOMAIN`. For an App
  made before, add the callback URL `https://plugins.<domain>/_auth/callback`,
  generate a client secret, copy it into a file, and run:

  ```bash
  tehas setup --app-client-id <Client ID> --app-secret-file <file>
  ```

  Remove the file afterwards. Step by step:
  [The client, for the plugins' sign-in](/github-app#the-client-for-the-plugins-sign-in).

**The edge.**

- In the proxy in front of the host, add `plugin-[a-z][a-z0-9]*` and
  `plugins` to the matcher of the edge's names. With
  `TEHAS_EDGE_ONE_LEVEL=on`, pass those names on without rewriting `Host`.
- In Cloudflare, add a cache rule that bypasses the cache for both names. A
  page behind a sign-in must never sit in a shared cache.

[Plugins' views](/edge#plugins-views) has the matcher, the one-level form
and the cache rule as you write them.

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
  A part tehas does not know, a range such as `>=2.1` and an empty
  `requires` are refused. Nothing checks a need against a running version
  yet.
- A view's `area` (`top` or `bottom`), `group` and `order` place it in
  industry's navigation, with the plugin's own `groups`, each
  `{id, title, area, order}` and an optional parent `group`. A group named
  must be one of the manifest's, and a menu is two levels at most.

## The reference plugin: Floorplan

[tehas-app/tehas-plugin-floorplan](https://github.com/tehas-app/tehas-plugin-floorplan)
draws a [Floorplan](https://github.com/haydenschmitty/floorplan) map of the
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

## Reference

- [tehas plugin](/tools-control#tehas-plugin): the subcommands, runs, the
  tick, hooks and their exit statuses.
- [The settings table](/tools#instance-settings): every `TEHAS_PLUGIN*` rule.
- [tehasbot](/tools-tehasbot): the units' commands.
- [A GitHub App](/github-app): its permissions and the sign-in's client.
- [The edge](/edge#plugins-views): the plugins' names and the gate's address.
- [What the feature leaves visible](/contract#plugins) while it is building.
- [Features](/features): how far plugins are built and proven.
- The schemas in `api/`: `plugin-manifest.schema.json`,
  `plugin.schema.json`, `plugin-review.schema.json`,
  `plugin-context.schema.json`, `plugin-ctx.schema.json`,
  `plugin-test.schema.json`, `plugin-verdict.schema.json` and
  `adapter-routes.schema.json`, an adapter's route table.
