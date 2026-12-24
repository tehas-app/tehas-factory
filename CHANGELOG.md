# Changelog

What each release of tehas changes, and what an adopter must do after
updating to it. Newest first. A release's section is `## vX.Y.Z (YYYY-MM-DD)`
with `### Changes` and `### Adopter action`; "None." is a valid action.
`scripts/tag-release.sh` refuses to tag without an Adopter action, and the
release workflow takes the release's page from its section
(`scripts/release-notes.sh`). Work in progress goes under `## Unreleased`;
`scripts/tag-release.sh` renames it to the version in a pull request before it
tags a release, and starts a new empty one above it. A prerelease's page is
what is new under `## Unreleased` since the tag before it.

A pull request does not edit this file. It adds its lines in
`changelog.d/<issue>.md` (named after the branch, each `/` a `-`, when there is
no issue), under `### Changes` and `### Adopter action`, either of which may be
left out. `scripts/release-notes.sh Unreleased` shows them in the Unreleased
section, and `scripts/tag-release.sh` moves them into the release's section in
a pull request before it tags, with the head's `scripts/collect-changelog.sh`.

## Unreleased

### Changes

- The plugin operator runs a plugin's JavaScript: it joins the entry and the files it imports into one script, refuses by name what joining would change the meaning of, and loads it into the pinned engine, one fresh instance a run. A driver that throws, answers a promise or answers no text ends its run with the reason. No release carries the operator yet, and nothing sends it a script yet (#3298).
- The operator's `wasm.load` and `run.module` are real now, not stand-ins: `wasm.load` answers only the modules the ask carried, each as its own wasmtime instance given no imports beside the pure-compute set (`env.abort`, the null WASI preview 1), and refuses any other name; `run.module` runs a manifest module the ask carried as a program, on a store of its own, and answers the exit it ended with. (#3298)
- The start gate reads the manifest's modules at the pinned commit when the hook is JavaScript, from one budget shared with the script's files, so a plugin's own modules ride with the ask. A module the pinned commit cannot answer, or a set past the bounds, holds the start as no answer, never a half set. (#3298)
- The cap on a component ask's bytes is an instance setting, `TEHAS_PLUGIN_COMPONENT_MAX`: a whole number of mebibytes from 1 to 64, 32 MiB when the setting is absent. The poll that sends an ask and the door that reads one read it as one, so an ask the parts let through always reaches the door whole (#3298).
- The operator keeps its own compiles of audited components: the second ask of one component deserializes from the operator's cache instead of compiling again, a corrupt entry falls back to a compile and is rewritten, and the cache keeps to its size bound by letting its oldest entries go first (#3298).
- A kept compile is deserialized only when it matches a record core keeps: an ask that stores an entry answers with the entry's name and its bytes' sha256, the poll records it in the plugin's directory under the instance's home, where the operator's user cannot write, and every later ask of those bytes carries it. A cache file with no record, or with bytes that do not match it, is deleted and the audited bytes are compiled afresh and recorded again (#3298).
- A component run is given the clocks, the random and the standard streams of WASI 0.2.12: what it writes to its standard output and error reaches the run's log under the same caps as a module's writes, its stdin reads as ended, the clock's timers are refused by name, its `exit` ends the run by its code, and a component importing a file or a socket fails to link and names the import it could not answer (#3298).
- A gated plugin whose hook is a compiled component now has its manifest's modules read at the pin and carried with the ask, as they are for a JavaScript hook: from one shared budget, whole or nothing, so its run's `wasm.load` and `run.module` answer the modules the manifest names (#3298).
- What a plugin's run writes to its streams is bounded in the operator's own memory: a write longer than the stream last said it would take is refused as the stream error names it, bytes past the run's total are dropped the way the log drops them, and a line of no ends is scanned once through, so a guest that floods cannot grow the host (#3298).
- A component run that polls its streams ends cleanly now: the handles a poll's list lent are given back as the answer returns, where a run that polled a stream once used to end in a trap at its close with the handles still in its hands (#3298).
- The operator answers the WASI names of a component run with typed functions now: a component that names one of those interfaces with the wrong shape fails to link and says which import it could not fit, where the same component once reached the answer with a call its type had no room for and crashed the run (#3298).
- bootstrap.sh carries the instance's cap on a component ask onto the door's unit, with `--component-max` and kept from the installed unit on later runs, and install stops when the door's unit and instance.env name different numbers, so the door reads asks at the bound the poll writes them with (#3298).
- A component run that calls `exit` in the middle of its work now ends by naming that it exited before answering, with the code its status gave: ok ends as code 0 and an error as code 1, where every exit once said the same words and the same code whatever its status was (#3298).
- A cold compile longer than the ask's run time is answered instead of looping: the door says when the component is ready and the run's time starts there, with the compile held to its own fifteen-minute bound, and the kept entry is recorded with core even when the run itself then fails or passes its time, where one slow compile once made every later ask compile the same bytes again (#3298).
- A write of nothing but line ends is taken through the sink once, with its bytes moved once instead of after every line, so a megabyte of short lines finishes in steps of its size rather than of its square (#3298).
- An answer the door's reader cannot be asked to read is refused at its head: a frame claiming a body wider than any answer there is is turned away before a byte of it is laid out, so a claim is no longer a way to make the reader allocate (#3298).
- A component that asks its stream error what went wrong now hears the words: the door answers the interface's own `to-debug-string`, where the question it linked went by another name and no guest could ask it (#3298).
- An ask of a plugin is given up at its own time again: a silent door ends a script ask at the run's timeout, where the compile's fifteen-minute bound once held every kind of ask to it (#3298).
- A record the door reports must answer to the bytes core sent: an entry named for another component's hash is refused and said on the log, and core keeps one record per entry name, so no report can replace a record it once vouched for (#3298).
- A compile that runs past the door's bound no longer holds the plugin's place: the place is freed at the bound and the ask answers as timed out on the compile. An entry a late compile stores is remembered by the operator and brought to the next ask of those bytes with the door's word, so the record of the compile lands with core even when its own asker was gone before it finished (#3298).
- The record of entries keeps to its bounds by refusal, never by eviction: a report naming a new entry when the file is full, or naming a fifth name under one component's key, is refused and said on the log, and a standing record moves for no flood of names (#3298).
- An entry name carrying a multi-byte character is refused at the door's reader as a bad shape instead of panicking the core: the name's parts are judged on bytes, and a frame that would cut a character in the middle is turned away whole (#3298).
- An ask carries every name the record holds for its bytes, and the operator deserializes only the one naming its own engine's tag: a rebuild's stale tag compiles afresh, and an ask written before this shape still carries one record, so a new door answers an old poll, and an old door answers a new poll only while it carries a single record (#3298).
- Slow compiles no longer stack: at most one compile runs per component's bytes and two in all, and an ask whose compile of those bytes already runs is answered busy at once. The gate holds on the busy answer, fails closed and asks again next poll, so an abandoned ask no longer makes the door wait a fresh compile of bytes someone is already compiling (#3298).
- The record of kept compiles is kept live as a plugin ages: the poll stamps the record file with the operator's build as it reads the installed program itself, and an ask of a new build drops every record of the old one; when the pinned component's bytes stand under no record at all, the records of the other bytes go with the release they answer for. What prunes is only what the poll reads itself, the program's bytes and the pin's bytes, never a word an operator reported, so no forged report moves a record that stands (#3298).
- The ask that reports a kept compile no longer deletes it: when the door tells an ask of an entry a compile kept after its own ask was answered, that ask is answered busy — the gate holds, fails closed, and asks again next poll — and the ask that comes with the record deserializes the kept compile, where one slow compile once cost two over-bound compiles of the same bytes and a compile place held for both (#3298).
- A kept compile file is read within a bound of its own, not the whole cache's: four times the largest component the instance setting admits, so a planted file of a wilder claim is refused at the size it claims and costs the door a bound, never a gigabyte, however many asks read planted files at once (#3298).
- install.sh reads a plugin door unit written before the component cap line existed as the door reads it, checking it against the default cap instead of stopping the install over its missing line; an instance that sets another cap still stops the install until the unit is rewritten with it (#3298).
- The alert that the plugin operator keeps crashing is raised on a host: systemd reports such a unit as failed with the reason of its last end, `exit-code` or `signal`, and the check looked for a word systemd does not use there. It reads the unit's state now, and a test makes the loop on a real service manager (#3300).
- On pi-rukas v0.16.0, a lean run that read no `pi-spec v1` block, that stopped on the repository's `.pi/work.json`, or that could not write a failing test for a criterion now parks with tehas's own words for that end. The park no longer points to a lean comment that does not exist, and lean's rules show once (#3548).
- A lean start needs a sandbox image of pi-rukas 0.16.0 or later. On an older
  image, or one whose version cannot be read, the start is refused and parked
  as a lean start the image cannot run, and the park names 0.16.0. Classic is
  not affected (#3549).
- `.pi/work.json` gives the lean driver step budgets sized to this workspace: specify, build, challenge and review each run up to 800 turns and 150M tokens, with 45, 90, 30 and 45 minutes (#4238).
- `verify.format` is `scripts/lean-format.sh` now: `xtask lean-format` formats one test through rustfmt on standard input, so a test naming a module it has not written yet still formats. `xtask lean-test` refuses a test whose own module is missing. The lean scripts drop `--offline`, so a cycle container with an empty cargo registry fetches what it lacks (#4238).
- The repository follows tehas-standard std5 (`.tehas/tehas.toml`,
  `version = "std5"`), with std5's architecture script. std5's three
  checks join `.tehas/architecture.toml`: `kit-dom-outside-render` at 51,
  the legacy dashboard that 3.0 removes; `model-imports` at 6, two
  helpers not yet pure modules; and `model-property-test` at 0, since
  every page model has its property test.
- The repository keeps jigs (tehas-standard std5 repository.md §10).
  `.tehas/jigs/jigs.toml` names the standard's jigs: binary, contract,
  feature, record, port and jig. The factory's own fuzz-target jig
  writes the 17 fuzz targets from their specs in `fuzz/specs/`, and
  `fuzz/Cargo.toml`'s `[[bin]]` list is its region. `tehas-jig check`
  (tehas-jig 0.4.0) holds the generated files to their specs.
  (tehas-app/tehas-factory#4996)
- The plugin operator gets its socket: `bootstrap.sh plugins` installs `tehas-op-<id>.socket` beside its service, which listens at `/var/lib/tehas/<id>/door/op.sock`, starts the operator at the first ask and hands it the socket. The directory is root's and only the instance's login user may connect. The service names that user to the operator, which it did not before (#5143).
- The start gate finds the operator by the instance's record instead of the adapter's socket directory, so it has an address on a host with no adapter upstream too (#5143).
- The workspace no longer holds the crates kept for the wiki and given plugins: the wiki renderer, its collector and the image description words leave core, as the wiki plugin keeps its own render code and the given plugin its own description rules (#5636).
- The adapter's world is `tehas:adapter@3.1.0`. It only adds to 3.0.0: the code host's `diff` and `merge-ways`, its writes' `set-draft` and `merge-as`, and a read-only `runs` resource that lists the newest runs of a project's automation a page at a time and reads one run. The host still loads a component built for 3.0.0, and answers each method it lacks `refused` of `unsupported`; it serves each of the new methods to a component of 3.1.0 (tehas-app/tehas-factory#5666).
- The adapter host serves the code host's `diff`, `merge-ways`, `set-draft` and `merge-as` to a component of 3.1.0, and sends a component of 3.0.0 nothing for them. A cycle, a session and an agent may make a change a draft or ready; `merge-as` needs the merge grant and merges the cycle's own change alone. A merge that drops the head deletes only the change's own branch, never a fork's or the default branch, and where that branch still stands after the merge the answer names it: the merge is done all the same. Asked again at the merged head, `merge-as` is done again and merges nothing more. Asked to drop a fork's head or the default branch, or asked of a change closed unmerged or merged at another head, it is refused and merges nothing. A person's own token is served all four (tehas-app/tehas-factory#5666).
- The adapter host can mint a host-held token for the supervisor of a cycle, a planning turn or a dev session: the cycle's Contents and Pull requests write and Issues read, with Actions, Checks and Statuses read beside them, asked of the upstream under the new grant `cycle-lend`. Only the host's own call asks for it, and no container is given it. The token a container is given keeps its permissions exactly. The merge grant's scope, which had no permissions, is bound to the same set. The plugin grant tables and the vetted entry now take the `cycle-lend` grant, held within `full` (tehas-app/tehas-factory#5666).
- The adapter host serves the `runs` of a component built for 3.1.0: a page of the newest runs a filter takes, with `more`, and one run by its number. The dispatcher's, the cycle's, the console's and the MCP server's sockets serve them, and the agent's; the plugin gate's does not. Every scope that reads opens them, `files` does not, and a person's lent token does not. A page with more runs than were asked, a run the filter does not take or a run twice is refused as unread, and the runs' calls are metered and reported as the runs' own. GitHub may still refuse the read where the token holds no Actions read (tehas-app/tehas-factory#5666).
- A cycle's container can ask port methods of the adapter host through forge.sock, the socket of the cycle's supervisor, mounted read-only at `/run/tehas/forge` with no token in it. `tehas work` serves it as the cycle and, on the direct path, lends each call a token it keeps in memory: the app's own for an issue write, the host-held one of `tehasbot adapter-token --lend` for every other call. Its issue writes are held to the relay's rules, and the relay and forge.sock share one count of 50 writes, a pull request's writes through forge.sock among them. Every write through it is held to the project's id on record as the relay's are, so a project deleted and made again under its name is written on through neither. Where the socket's path is longer than 107 bytes, the cycle runs without it, says so in one line, and the relay serves (tehas-app/tehas-factory#5666).
- A planning turn's container and a dev session's container on the app's token have forge.sock too, mounted read-only at `/run/tehas/forge` from their own state with no token in it. `tehas plan` and `tehas dev` serve it while the container runs, as the session, on the direct path lending each call the host-held token of `tehasbot adapter-token --lend`, and remove it when the container ends or the command stops. Its writes are held to the project's id on record and to the session's scope, not to the relay's rules. It rides the cycles' socket, so any two busy supervisors, of cycles, turns or sessions, fill its 4 places. A host with no adapter host serves none (tehas-app/tehas-factory#5666).
- `tehasbot adapter-token --lend` makes the token the supervisor of forge.sock lends its own calls for a cycle, a planning turn or a dev session, so their reads of checks, statuses and workflow runs are answered: the container's own permissions with Actions, Checks and Statuses read, on the project alone; on a read-only instance the read-only ones. It is kept in `state/adapter-lend`, which no container is given, and a container's own token does not change. The supervisor refuses every merge that a cycle, a planning turn or a session on the app's token asks, before anything is sent. Where the app's installation lacks one of the reads, the command ends 4 and the container's own token is lent, with one line that says so; a rate limit or another failure lends nothing (tehas-app/tehas-factory#5820).
- tehas-forge, the program a container is to ask forge.sock with, is in the workspace. It views, searches, opens, edits and comments on issues, lists an issue's comments, and comments on a pull request. An answer is one line of JSON, and every other end of a call has an exit status and one line of words. It writes only a port, a method and its arguments, holds no token, opens no network connection and reads no variable of the environment. Run as `gh` it answers `--version` as gh 2.107.0 with its own name beside it, and refuses every other line with exit 64. No host and no image has the program (tehas-app/tehas-factory#5819, tehas-app/tehas-factory#5666).
- `scripts/verify.sh` names each law of the plugin operator's units that this host cannot run, on a line `skip  <law> (<reason>)`, where it counted as passed without a word or failed for a fault of the host. `TEHAS_USER_UNITS_REQUIRED=1` makes such a law fail with its reason (#5691).
- The adapter host now keeps one of its 16 connections each for the dispatcher, the console and the MCP server, a place no other socket can take. The other 13 are shared. All running cycles together hold at most 4 of them, and the agent at most 3. A cycle's own connections count against its 4: its supervisor's, its attachment checker's and its status pass's, for every program a cycle starts carries the cycle's mark, and a command that would use the console's socket uses the cycles' socket under it. The dispatcher's poll runs its status and its tidy on the dispatcher's own place, one connection at a time each, while the poll holds none. So however many cycles run at once, the poll's status run and tidy, one connection of a console command and one of an MCP read are each still served. A second connection of the dispatcher, the console or MCP past its own place takes a shared place if one is free, and otherwise is refused at once: it is closed unread and nothing is sent; a console command asks once more after 2 seconds, and no other client but the status run retries. Any connection past its share is closed unread, as the agent's was, and its caller reads it as a host that is not there, with nothing sent (tehas-app/tehas-factory#5753).
- The host's bound of 4 for the cycles is below the 7 cycles an instance may run at once (`TEHAS_MAX_CYCLES`): no more than 4 cycles' host connections, checkers and status passes included, run at once together, and a further one is refused unsent until a place frees (tehas-app/tehas-factory#5753).
- The dispatcher's poll runs `tehasbot status` and `console tidy run` as its own work: it sets the dispatcher's mark, `TEHAS_DISPATCH_MARK`, on the runs it starts, and they ride the dispatcher's socket and its kept place, no longer the console's. The poll closes its own connection to the adapter host before each run and opens a new one at its next call, so it holds none while a run goes. The cycle's mark wins where both are set, so a status pass a cycle starts still counts against the cycles' 4. The settings load keeps the mark, and the closed start of an attachment checker drops it (tehas-app/tehas-factory#5769).
- Each of these runs holds one adapter host connection at a time. The status run's writes, reads and pages share one, which it closes before its children start (the epics' read and the MCP server's tickets, each holding one of its own), and it opens one again after them only to mark the issues it found shipped. The tidy's words, reads and writes share one. What each run reads, writes and prints is unchanged (tehas-app/tehas-factory#5769).
- `TEHAS_PLUGINS` takes a version in place of a commit, as `floorplan=https://github.com/tehas-app/tehas-plugin-floorplan@v1.2.0`. The grants line still names the commit that runs. `tehas update` refuses the plugin when the tag is at another commit or gone, or when the manifest names another version. `tehas plugin review <name> v1.3.0` reads a version before you set it, and `tehas plugin` shows the version beside the commit. A tehas before 2.3 stops with 78 on a version: write the commit back before you go back (tehas-app/tehas-factory#5803).
- The supervisor's replies on forge.sock have one reader, beside their writer. tehas-forge reads them with it, and nothing changes on a host (tehas-app/tehas-factory#5819).
- tehas-forge never tells a write that was made as a refused one. Where the answer of a write cannot be printed it ends 7, or 141 on a closed pipe, and one line says that the write is made and to read before asking again. A body that does not end and a connection that is not taken end after 120 seconds with nothing sent. A flag does not take a next word that begins with a dash: such a value is given as `--title=--x`. Characters that are not seen or turn the order of a line are escaped in what it prints. No host and no image has the program (tehas-app/tehas-factory#5819).
- forge.sock is served also on a host that names an upstream (`TEHAS_ADAPTER_UPSTREAM`), for a cycle, a planning turn and a dev session on the app's token (a session with `--login` is served there as that person, with the person's own token and no scope word). No token is made, held or lent for them there: each call carries a scope word, and the adapter host writes what the upstream may lend it, by the word and the port. A cycle's calls on the issue write ports go as `cycle-issues` (Issues write and Metadata read, no Contents and no Pull requests), every other call as `cycle-lend` (the permissions of `tehasbot adapter-token --lend`), and every call of a read-only instance as `read`. The relay's rules and its one count of 50 writes hold as on the direct path, and a merge is refused before anything is sent. What the direct path sends for them does not change (tehas-app/tehas-factory#5821).
- An upstream that does not know the words `cycle-lend` and `cycle-issues` refuses the call: the container is answered `forbidden` with the word `not-served`, the call is not asked again, and no wider word is tried. A write refused so is none of the cycle's 50, and the relay serves a cycle's issue writes there as before. A call that may have done a part of its work is never answered so (tehas-app/tehas-factory#5821).
- `tehasbot adapter-token --lend` sets the folder `state/adapter-lend` to mode 0700 at each ask, also where it only hands on the token kept there (tehas-app/tehas-factory#5821).
- The reader of a plugin's manifest and the words of `tehas plugin review` are a crate of their own, `console/plugin-manifest`, which a tool outside this repository can build from a release's source. Nothing reads or prints differently (tehas-app/tehas-factory#5829).
- `tehas plugin review` says `not grantable in this release` of an ask no grants line takes, in the text and in `--json`, and a warning names what the line to write leaves out. Two token counts in one manifest give one `model:` in that line, which the factory takes (tehas-app/tehas-factory#5830).
- A merge asked of the adapter host with `merge-as` now names the base branch the caller checked the change against. A change that merges into another branch, or that was merged into one already, is a `conflict` of `changed`: nothing is merged and no branch is deleted. A site that cannot hold a merge to a base leaves a moment between the adapter's read of the change and its merge. The interface stays `tehas:adapter@3.1.0`, so an adapter built against an earlier text of 3.1.0 has to be built again (tehas-app/tehas-factory#5843).
- The adapter's interface says that a plain `merge` asked again of a change already merged at that head is done and merges nothing more, and that an edit of a ticket or a blueprint is compared with the revision just before it is written, so a change made in that moment is replaced on a site with no conditional write (tehas-app/tehas-factory#5843).
- A dev session on a person's token (`tehas dev --login`) has forge.sock too. `tehas dev` answers it as that person, with the person's own token, which it reads from the login's folder at each call and never sends through the socket. A token that is gone, past its end or of another account answers `signed-out` with nothing sent. The supervisor rides the console's socket with one connection, and only while a call waits. What the session writes is the person's own and is never marked as the factory's, and on a read-only instance it writes nothing. Where the host names an upstream, the session is served as far as the upstream serves a person's token; industry does not serve one to a factory yet (tehas-app/tehas-industry#3339). With no adapter host one line says that the container has no code host command. Not yet through it: reading an issue, its comments or its labels, searching issues, listing the newest ones or the project's labels, reading a pull request or its conversation, listing pull requests, editing an issue's title or text, and reading workflow runs. Each of these answers that it is not served yet, not that the input was wrong (tehas-app/tehas-factory#5821).
- Nothing a `tehas dev --login` session sends through forge.sock can approve work or start it by itself in the person's name; the contract page names what it can still do to work the person approved. Of tehas's own labels it sets and takes off `tehas:refine` and `tehas:finish` alone, and it posts no comment that approves a start, names what a `tehas:blocked` issue waits for, or only asks for a retry. The refusal says to do that in the browser. Labels of your project's own pass (tehas-app/tehas-factory#5821).
- Each write such a session sent is one line in `state/person-writes.log` on the host: the time, the login, what it did, the number and how it ended. No title, text or token is in it, no container is given it, and it keeps the newest lines within 1 MiB (tehas-app/tehas-factory#5821).
- An edit of an issue whose read before it failed ends as that read did, and no longer as an issue that is not there (tehas-app/tehas-factory#5856).
- The adapter host serves twenty methods more to a person's own token, on the console's socket alone: reads of issues, tickets and changes, and the writes that open, edit, comment on and label them (tehas-app/tehas-factory#5821).
- `console dev token` keeps the id of the account a person's token was proved to be, in the file `account` beside the token (tehas-app/tehas-factory#5821).
- `TEHAS_PLUGINS` takes no address with an empty, `.` or `..` part in its path, as `https://h.example/one/../two/plugin`: it can name another repository than it reads as. If your settings hold one, `tehas update` and every other command stop with 78, name the plugin and say which address to write in its place, or that it names no repository. One slash at the end is still taken (tehas-app/tehas-factory#5859).
- `tehas plugin take <name> <commit>` takes the code of a pinned plugin from standard input, as a git pack of that one commit, for a factory that cannot fetch the plugin itself. Only the commit in the settings is taken, a refused pack leaves nothing behind, and the review, the grants and the checks of `tehas update` stay as they are. `features` of `tehas api --json` has the word `plugin-take` (tehas-app/tehas-factory#5862).
- The lean lab's work (lab/lean-2.2): lean's park tests, step budgets, a
  format step that reads standard input, and the floor's line.
- With `TEHAS_MILLWRIGHT_EPICS=on`, a person's `tehas:ready` on an epic covers the sub-issues that were open at that moment, with the titles and texts they had. A sub-issue written after it, one whose title or text anyone changed after it, the person's own account included, and one that was opened again after it no longer start on the millwright's `tehas:ready`: the label comes off, and the log and one comment on the issue say why and which label goes on. The millwright may still plan a sub-issue of an approved epic, but the new plan then waits for a person (tehas-app/tehas-factory#5821).
- Known limit: tehas does not see when an issue was linked to an epic. An issue written before the approval, and open and unchanged since, still starts on the millwright's `tehas:ready` when it is linked to the epic after the approval. It may be one an agent filed and no person has read, so look at the list of parts of an epic you approved (tehas-app/tehas-factory#5821).
- When the operator's door refused a plugin's run and closed the connection before the whole request had been sent, the hold said that the plugin operator stopped during the run. It now says that the plugin operator is not running, as for every other refusal. The act was held either way.
- The plugins' gate's socket on the adapter host now holds at most 2 of the 13 shared places (`MAX_GATE`). The gate answers the web, up to 64 connections at once, and before this its socket had no bound of its own, so web traffic could take every shared place and leave the cycles and the agent refused. Past its 2 a gate call is refused at once, closed unread with nothing sent, and the gate answers its web caller as it does when the host is away: a 503 page saying the host could not be asked, a bare 503 to a call of a view, and a 403 to a press, as for any failed access check of a press. However much the web asks, a cycle and the agent are each still served beside it, and so are the dispatcher, the console and MCP.
- A status run, the dispatcher's poll's or a cycle's, whose first connection the adapter host refuses by closing it unread with nothing sent now asks once more after 5 seconds, the host's own quiet limit, where v2.2.1 has it ask after two (tehas-app/tehas-factory#5719); the other commands of the console keep the two seconds. The run cannot tell such refusals apart and retries any of them: past one of the host's bounds, or of a caller the host does not admit, such as a user missing the instance's group. Nothing of the run was sent, so nothing is sent twice. Refused again, the run says so and ends as before, and the next run asks again. A refusal in the host's own words is not retried. The words of a refusal that closed the connection unread now say what the run saw: "the adapter host refused the realm question: the host closed the connection unread: past a bound, or a caller it does not admit", with the socket. The adapter host's own log names which refusal it was.
- The classic start that followed a lean run which lean declined is gone.
  Only 2.3.0-alpha.2 had it. An issue that lean declines before any model
  call waits for a person, whoever chose lean. Classic stays the default
  driver.
- A state store that 2.3.0-alpha.2 made or migrated is refused, with exit 78
  and what to do, and nothing recorded in it changes. That alpha gave the
  schema number 36 to a change no other release has, so such a store passed for
  an ordinary one and stayed without a column the dispatcher's polls write.
  `tehas update` stops before it installs anything.
- A plugin write to `/state` whose bytes the disk refused after the file
  was made no longer leaves that empty file behind. Such a write already
  took back the directories it had made; now it takes back the file it
  made new too, so a write that answered failure keeps nothing under
  `/state`: no husks of failed writes stand there, and their bytes and
  entries do not spend the plugin's totals for good. A file that stood
  before the write stays there, but its old contents are gone, as before.
- The plugin operator's test-only hooks (compile delays, counters and stand-ins its laws read) now stand behind a `testing` feature that no shipping build turns on, so the release program carries no code that only its own tests use.
- A plugin whose gate component fails to compile could keep other plugins waiting while it compiled again and again on every poll. Now each plugin gets one compile at a time, and a component that fails for what its own bytes hold is remembered: later asks of it are answered at once, with the same result, and nothing is compiled again. A failure that came from the host running short of memory, threads or file handles is not remembered, and the next ask tries that component again.
- Loading a module is bounded too. A run compiles each module once and reuses what it compiled, and at most two module compiles run at a time across all runs. A run that has to wait for another to finish never waits past its own deadline. If the engine cannot compile a module, the run remembers that and later loads of the same module answer with the same refusal without compiling again.
- A vetted list can carry a plugin package built outside tehas: its entry
  names the modules by hash under `external` instead of rebuilt ones, and
  the source they were built from. `tehas plugin list` and the plugin
  status say `external` beside such a plugin, and `tehas plugin review`
  asks you by name, saying it is built outside tehas, not rebuilt. A host
  that does not know the field refuses a list that carries it, so nothing
  runs unhashed.
- `tehas plugin --json` prints `external`, always `true`, beside `vetted_serial` in the row of an external plugin and in no other row, the same answer the listing gives when it says `external` beside a plugin's name: the vetted list the host accepted has a standing entry of that plugin at the row's commit flagging a package built outside tehas, vetted by its sha256 alone and not rebuilt. A row without the field is not the same as rebuilt: a plugin no accepted entry covers has none either. An industry up to 2.2.0 refuses the adapter's row for a field it does not know, so the field stands only where it is true (tehas-app/tehas-factory#5902).
- A plugin's gate hook can now be a compiled WebAssembly component. The
  gate's door has always run one, but vetting refused it, so no hook of
  this kind could be installed. Vetting now accepts it. A gate hook
  written in JavaScript works as it did, and so does every other module
  of a plugin.
- The gate hook's component is now read up to 32 MiB, the size the door
  already takes for a component (`TEHAS_PLUGIN_COMPONENT_MAX` by
  default). A 12 MB hook built by componentize-js can reach the door.
  The plugin's other modules, a view's module and an adapter's
  component keep the 8 MiB cap they had before, and so does every
  module that is not the gate hook's entry.
- `cargo xtask adapter-vet` accepts the grant `cycle-lend` in the shipped
  plugin entry although the pinned GitHub plugin does not ask for it yet.
  It must stand on the two rows that mint a token, with exactly the
  permissions the factory lends, and the tool prints that it used the
  exception. Any other grant the plugin does not ask for is refused as
  before. `--write` keeps this grant, or stops without writing. The tool
  fails once the plugin asks for the grant itself, so the exception cannot
  stay behind (tehas-app/tehas-plugin-github#371).
- A plugin's skill may be written as std5 has it: the manifest names it by its folder, `skills/<name>`, and its `SKILL.md` has a `name`, a `description` of up to 1,024 characters and the Agent Skills specification's optional fields. A skill's name may have digits and 64 characters, in the ask `skill:<name>` too. Today's form is still taken. `tehas plugin check` notes a skill without a `name`, and one that no chat shows (#5728).
- `tehas plugin enable <address>[@<version>]` turns a plugin on: it shows the review and the lines of `instance.env`, writes them after one yes and runs the plugins' step of `tehas update`. A plugin that was turned off comes back the same way (tehas-app/tehas-factory#5804).
- `tehas plugin update <name> [<version>|<commit>]` moves a plugin to another version, the newest final release when none is named: it shows the review, writes the two lines after one yes and runs the plugins' step of `tehas update`. `--tokens <number>` says how many model tokens one run may spend, never more than the plugin asks for (tehas-app/tehas-factory#5804).
- `tehas plugin review` names the number of model tokens in the grants line: the lower of what the plugin asks for and what it has (tehas-app/tehas-factory#5804).
- `tehas plugin disable <name>` turns a plugin off at once and `tehas plugin remove <name>` takes it away. Each shows the lines of `instance.env` it writes and asks for one yes, or takes `--yes <commit>` with the commit that runs. Where another program writes the factory's settings they write nothing and exit 78 (tehas-app/tehas-factory#5804).
- Run as `gh`, tehas-forge answers the reads of issues and of the project that pi-rukas runs: `issue view` in plain text and with `--json`, its comments, `issue list` with and without `--search`, `repo view` and `api repos/OWNER/NAME --jq .private`, with the fields and forms of gh 2.107.0. What the adapter does not give is left out and never made up, and a list that may be cut ends 1. Every other line, a flag or a field it does not know among them, is refused with 64 and asks nothing. `label list` ends 10 and asks nothing, because the adapter's interface does not give the labels' own names yet. The program's own face has `ticket view`, `ticket recent`, `ticket marks`, `code facts` and `code merge-ways`. No host and no image has the program (tehas-app/tehas-factory#5822, tehas-app/tehas-factory#5666).
- `tehas update` and `tehas plugin review`, `update` and `enable` fetch a plugin from a private repository, and ask it for the tag of a version, where the adapter's app is installed on that repository. The token reads that repository alone, is made for that one question or fetch, and is kept nowhere. A public plugin on that code host is asked the same way where the app is installed. An instance with `TEHAS_ADAPTER_UPSTREAM` set cannot do this. A refusal says whether the code host was not reached or the account is missing, and what to do (tehas-app/tehas-factory#5861).
- With `TEHAS_MILLWRIGHT_EPICS=on`, an epic that could not be read at a poll no longer costs its sub-issues their label. Before, tehas took the millwright's `tehas:ready` or `tehas:plan` off, as if no person had approved the epic. Now the sub-issue waits with its label on, the log says which epic it waits for, and the next poll asks again (tehas-app/tehas-factory#5876).
- The adapter host serves two methods more to a person's own token, twenty-two in all since 2.2: the reads of the list of workflow runs and of one run, in a `tehas dev --login` session. The GitHub adapter of this release has no workflow runs, so they answer that they are not supported, never an empty list (tehas-app/tehas-factory#5821).
- `tehas plugin review`, `enable` and `update` print the `note:` lines on a plugin's skills that only `tehas plugin check` printed, before anything is granted: that no chat shows a skill, and what its author adds; that its file has no `name`, which std5 asks for; that it names a chat that is gone. `--json` has no notes, as before (tehas-app/tehas-factory#5728).
- The factory's own token reaches the repository of `TEHAS_REPO` alone also where the adapter's app makes it without an adapter host, as at a first `tehas setup`. It still has every permission the app holds. The host's git can then read no other private repository with it: a private fork named by `PI_RUKAS_REPO`, or a private platform checkout over https, needs an SSH key of its own, as it does already where the adapter host makes the token. After the repository is renamed on the code host, commands may stop until `TEHAS_REPO` has its new name; the refusal says so. `tehas setup --force` with another repository drops the tokens kept for the old one (#5882).
- `tehas version`, or `tehas --version`, prints one line with the release and the commit a host runs. On a host that runs from a checkout the line says so, with the branch or tag and whether the checkout has changes of its own. What is not known is said. It needs no settings, no state store and no token (tehas-app/tehas-factory#5883).
- The fetch of a plugin follows no redirect, also where this host's git settings allow one for the plugin's address. The refusal says so: name a repository that moved by its new address (tehas-app/tehas-factory#5895).
- Run as `gh`, tehas-forge prints the project's address: `repo view --json url`, alone or beside other fields. `issue list --search ... --json url` takes the address of each issue found from the adapter and no longer reads each issue for it, so such a line makes one search and no more. A container may ask two calls more through forge.sock for this, the address of an item of its own project and that of the project. They send nothing to the code host and are lent no token. Where the adapter has no address the field is left out and one line on standard error says so. No host and no image has the program (tehas-app/tehas-factory#5822, tehas-app/tehas-factory#5666).
- With `TEHAS_MILLWRIGHT_EPICS=on`, closing an epic takes a person's `tehas:ready` on it back for good. Before, the old approval counted again as soon as anyone opened the epic again, the millwright included. Now an epic opened again after its approval approves nothing: the millwright neither plans nor starts a sub-issue on it, its label comes off, and the log says why. A cycle that already runs goes on (tehas-app/tehas-factory#5873).
- The manual now says that with `TEHAS_COMMENT_APPROVAL=on` an approval comment starts nothing at a poll that could not read the issue's label history. The issue waits with its label on, as it did before, and the next poll asks again (tehas-app/tehas-factory#5873).

### Adopter action

None on a release: it runs every cycle on classic. Only a lab build, made with
`install.sh --lab-build`, can turn lean on, and the image it builds follows
pi-rukas `release:1.0`, which is late enough. A lab host whose `instance.env`
sets `PI_RUKAS_FOLLOW` to an older line takes that setting out.

Run `sudo ./bootstrap.sh plugins <user>` again: it adds the operator's socket and its directory. No release carries the operator's program yet, so both units are skipped until one does.

On a host that names an upstream, the App needs read on Actions, Checks and Commit statuses, and its installation must have accepted them: without one of the three the upstream refuses every call that goes as `cycle-lend` (tehas-app/tehas-factory#5821).

- Who is concerned: a host with `TEHAS_MILLWRIGHT_EPICS=on` and a second app as the millwright (`TEHAS_MILLWRIGHT_APP`), where the millwright plans, files or opens again parts of an epic. Any other host has nothing to do.
- What to do: once a part has its plan, read it and apply `tehas:ready` to that part. To approve all the parts of an epic as they stand, apply `tehas:ready` to the epic again; the millwright then applies its own label to the parts as before.
- How to see that it worked: the part starts at the next poll with room. A part that still waits has a comment that begins "Tehas took `tehas:ready` off this issue" and says what changed after the approval (tehas-app/tehas-factory#5821).

Only for a host that ran 2.3.0-alpha.2 and has not put its store back since, also
one on a 2.2 release now: this release refuses its store. Before you update to
it, go to v2.2.2. That alpha was a tag and never a published release, so
expect a host still on it to run from a checkout, with no `~/tehas/current`: do
steps 1 and 2 of "Move a checkout host to releases" in the host page first. Then
run `tehas update --to v2.2.2`, and there put back the copy from before the update to
that alpha, the `tehas-35-<time>.db` in `~/tehas/state/backup` that has a
`tehas-36-<time>.db` of the same time. What the host recorded since then is lost.
Until v2.2.2 is published, use v2.2.2-rc.2, which treats such a store the same
way: write it wherever these steps and the operating page say v2.2.2.
A host has that copy when it came to the alpha from 2.0, 2.1 or 2.3.0-alpha.1. A
host first installed at that alpha has none and starts again with an empty store.
The steps for both are in the operating page, under "A host that ran
2.3.0-alpha.2".

A script that checks the output of `tehas plugin --json` against `api/plugin.schema.json` and refuses unknown fields must take the schema of this release where the host has an external plugin, a plugin pinned at a version, or a plugin granted a skill whose name has digits or more than 16 characters: the old schema refuses those rows. It worked when the script takes the output again.

- Who is concerned: a host whose git reads a private github.com repository other than that of `TEHAS_REPO` over https with the factory's token: a private fork in `PI_RUKAS_REPO`, a private platform checkout or a private submodule. Any other host has nothing to do.
- What to do: give the factory's user an SSH key that may read that repository, such as a deploy key, and run as that user `git config --global url."git@github.com:<owner>/<name>".insteadOf "https://github.com/<owner>/<name>"`. A credential helper of your own does not help: the factory's settings leave git none but the factory's for github.com.
- How to see that it worked: `git ls-remote https://github.com/<owner>/<name>` lists the repository's branches, in a shell of that user (#5882).

- Who is concerned: a host with `TEHAS_MILLWRIGHT_EPICS=on` and a second app as the millwright (`TEHAS_MILLWRIGHT_APP`), with an open epic that was closed and opened again after a person applied `tehas:ready` to it. Any other host has nothing to do.
- What to do: if the epic's sub-issues should still go on, look at them and apply `tehas:ready` to the epic again. The millwright then applies its own label to the sub-issues as before.
- How to see that it worked: a sub-issue starts at the next poll with room. One that still waits has a comment that begins "Tehas took `tehas:ready` off this issue" and says that the epic was opened again (tehas-app/tehas-factory#5873).

## v2.2.2-rc.2 (2026-12-23)

The second patch of tehas 2.2. It reads the open issues of larger projects, gives each waiting issue its own reason, says when the limit line of `tehas status` is out of date, and no longer tells a refused plugin run as a crash of the operator. A factory behind an industry pairs with industry v2.2.2-rc.1 or later.

### Changes

- When the factory has no room for another cycle, because the limit allows none or every slot is taken, `tehas order --json` gives each issue of the order its own reason. Before, every issue was `held` with the words of the limit, also one that would not start with room. Now an issue whose `tehas:ready` was applied by an account that may not start work, one under a planning session, one whose cycle runs, one that waits on another issue and one that is not ready each say so, and `held` is left for an issue that would start if there were room: by its label, by `tehas start`, by a Retry answered on its park or owed after a provider outage, or as a refresh of its pull request. `tehas blockers` shows the chains of those issues in such a poll too. Which issues start does not change, and the poll reads nothing more (tehas-app/tehas-factory#5714).
- An issue of the order whose label came off because its cycle runs or its planning session is open says `running` or `planning` in `tehas order --json`, where it said `not-ready`. One whose Retry or refresh is refused says why, and one the poll could not read is `unreadable`; both said `not-ready` as well (tehas-app/tehas-factory#5714).
- `tehas status` says when its limit line is out of date. The line shows the limit the last poll read; when the limit was set, changed or cleared after that poll and no poll has run since, the line now starts `read before the last change of the limit, made at <time>:`, also where the last poll read no limit and there was no line before. A cleared limit gives no time. The same limit set again is no change, also with another end, so a program that renews its limit every minute marks nothing; only a limit the last poll read as expired is marked, with no time, once it is in force again. `tehas status --json` carries it as `outdated` and `changedAt` in `limit`; both are new and are left out while the limit shown is the one in force. `tehas limit` prints the limit in force, as before (tehas-app/tehas-factory#5759).
- When the operator's door refused a plugin's run and closed the connection before the whole request had been sent, the hold said that the plugin operator stopped during the run. It now says that the plugin operator is not running, as for every other refusal. The act was held either way (tehas-app/tehas-factory#5813).
- The operating page says what a shutdown without a drain leaves: a cycle that ends in time waits for a person too, as a killed one does, and its pushed branch and its pull request stay on the code host (tehas-app/tehas-factory#5688).
- A factory works on a project with about 300 open issues; before, one poll could
  read fewer. How many it can read also depends on how fast the site answers,
  since one read has half a minute.
- When the open issues are too many for one read, the line in
  `~/tehas/logs/dispatch.log` says so, and what to do: close the ones that are
  done with.
- While the polls cannot read the queue, `tehas status` says since when, that
  nothing starts, and the last failure.

### Known issues

- The known issues of v2.2.1 hold for this release too, but for one: that an issue is said to be held by the limit although it would not start with room either is cured (tehas-app/tehas-factory#5714).
- Only for a host that ran tehas v2.3.0-alpha.2 and has not put its store back since. Its state store lacks a column that 2.2 writes, and no 2.2 release refuses it. You see it by the line `WARN: the cost of the poll was not recorded` in `~/tehas/logs/dispatch.log` after the polls. That line can have another cause, so where `sqlite3` is installed, ask the store: `sqlite3 -readonly ~/tehas/state/tehas.db "SELECT count(*) FROM pragma_table_info('poll_cost') WHERE name='adapter'"` answers 0 for such a store and 1 for a good one. Put back the copy from before the update to that alpha. What was recorded since then is lost.
  1. In `~/tehas/state/backup`, find the `tehas-35-<time>.db` that has a `tehas-36-<time>.db` with the same `<time>`. With more than one such pair, ask before you go on. Do not use a daily copy, a `tehas-36-` or a `tehas-37-` file.
  2. Follow "Backups and restore" in the operating page as far as `tehas state check`, with that file in the `cp` line. The check must say `schema      35` and `integrity   ok`.
  3. Run `tehas update --to v2.2.2-rc.2`, also when the host is on v2.2.2-rc.2 already. `tehas state check` must now say `schema      37`.
  4. Run the last three lines of the same block: the two that start the units, and `tehas limit clear`.

  A host first installed at v2.3.0-alpha.2 has no such copy. These steps are not for it. A host that follows git (`TEHAS_UPDATE_FROM=git`) runs `tehas update` without `--to`.

### Adopter action

Update a test host only: this is a candidate, and `latest` never points at one, so name the version.

On a factory that an industry runs, do none of these steps by hand, and do not take this candidate before the industry runs v2.2.2-rc.1 or later: follow its notes, where `sudo industry factory upgrade <project>` does the rest.

From v2.2.1, as the tehas user:

- End your development sessions first, and any `tehas plan` you started by hand. Then drain, update and let work start again:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.2-rc.2
  tehas adapter check
  tehas limit clear
  ```

  Root has no step to run: no unit changed, and neither did the sandbox. There is no setting to change. If you have not run root's step of v2.2.1 yet, the update prints it again.
- A program of yours that reads `tehas order --json` meets more reasons in a poll with no room: an issue that was `held` there may now say `running`, `planning`, `not-ready`, `unreadable` or another reason it already had in a poll with room. In any poll, an issue that was `not-ready` may now say one of these too (tehas-app/tehas-factory#5714).

From v2.2.2-rc.1: the same steps.

From v2.2.0 or 2.1: follow the Adopter action of v2.2.1 in this changelog, with `v2.2.2-rc.2` in place of `v2.2.1` in its commands.

The way back to v2.2.1, as the tehas user, on the same data. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.1
  tehas adapter check
  tehas limit clear
  ```

To stay on v2.2.1, make the file `~/tehas/state/update-hold`; without it the next `tehas update` moves the host up again.

## v2.2.1 (2026-12-23)

The first patch of tehas 2.2. It brings the GitHub plugin v2.0.2, fetches the packages of the sandbox over https, and lets the adapter host serve 16 callers at once in place of 8. A factory behind an industry pairs with industry v2.2.1.

### Changes

- The release brings the GitHub plugin v2.0.2 in place of v2.0.0. A project whose name begins with a dot, as `.github`, or ends in `.lock` gets a token again, so a host that serves one, which the notes of v2.2.0 told not to update, may now update; and a file attached in its own folder is fetched: the plugin's entry names such a project as a file name where it named it as a tag (tehas-app/tehas-plugin-github#310, tehas-app/tehas-plugin-github#351). The text of a blueprint, a ticket or a comment can be edited where its own markers, or a marker that cannot be read, stand alone on their lines, amid the text too, and each marker is kept (tehas-app/tehas-plugin-github#353); a new text of a blueprint or a ticket may end in a line end where the body holds only its own markers (tehas-app/tehas-plugin-github#328); a marker that stood alone between two paragraphs can be dropped by an edit, and the two keep one blank line between them (tehas-app/tehas-plugin-github#332); an issue that waits on more than 30 others can be given a wait or have one taken away (tehas-app/tehas-plugin-github#314); a comment may quote a marker in code; an author GitHub calls a contributor is read as an outside author on every read; and a check suite whose App is gone no longer makes a branch's checks unreadable. The plugin's known issues of v2.0.2 hold for this release; among them, an edit that also sets again a marker that stands amid the item's text is still refused (tehas-app/tehas-plugin-github#360).
- The agent can retitle, edit and close a pull request on a token that holds issues write and not pull requests write, as an industry's workshop mints it: on GitHub's refusal of the pull request's route, the GitHub plugin sends, since its v2.0.1, the same fields once by the issues route. The pinned entry vets the two writes, `code-host-writes.edit_change` and `code-host-writes.close_change`, with that second route, and each now reserves two writes of a pass, so in a pass with one write left they are refused as spent before any request. Opening a pull request still needs pull requests write, and the factory's own agent scope keeps it for that (tehas-app/tehas-factory#5661).
- An open issue whose history of label and title changes is longer than the GitHub plugin reads is no longer left out of every poll. The poll reads it again from its current labels, up to 20 such issues a poll, and says so: `WARN: the label history of #N is past what the board's read holds: it is read from its labels, and none of them is credited unless its own history reads whole`. A cycle of it is stopped, and its running mark cleared, as any other's. As the poll cannot read when the mark went on, the end on record is not told as that mark's own, and the issue is handed to a person with the note of a cycle that ended without changing the label, or never started. Its labels are credited only when its own history, read apart, comes whole; otherwise no work starts on it, and the poll says why it waits rather than holding it as unread (tehas-app/tehas-factory#5657).
- A planning session on such an issue ends when you take `tehas:question` off it. The poll goes by the issue's labels where it cannot read when the mark came off, and says so first: `WARN: the history of marks of #N is past what the read holds, so its planning session ends on its labels, which carry no question mark`, then `planning #N ended: its question label was taken off by hand` (tehas-app/tehas-factory#5657).
- When the connection broke while a write was being sent for the first time, the factory could record the write as not sent although a part of it had left. It could then send the write again, or tell you that it was safe to, without looking first. Such a write is now recorded as maybe sent (tehas-app/tehas-factory#5799).
- A project's own label whose name holds a dot or a space is taken off through the adapter host as it is put on: the space goes out as `%20` and the dot plain, in one segment of the path, and a name of `.` or `..` is still refused with nothing sent. The manual's contract names the rule of the `label` kind (tehas-app/tehas-factory#5609).
- With `TEHAS_WORK_IMAGES=on`, an issue in a private repository whose picture or file cannot be fetched no longer stops the start. The code host does not give the files of a private repository to the factory, so the link is left out with the reason `Not fetched: the repository is private, and the code host does not give its files to the factory.` and the fetch's own words, said on the issue with what was left out, and the cycle or the planning session starts with what came. Whether the repository is private is what the code host's facts say; where they cannot be read, a fetch that fails stops the start as before. A file that cannot be fetched in a public repository still stops the start. A reply in a planning session that links such a file still holds its turn. This is the factory's half of tehas-app/tehas-plugin-github#331 (tehas-app/tehas-factory#5775).
- The adapter host serves 16 connections at once, where it served 8, shared by all its callers as before, and its unit may use 2 GiB of memory, where it could use 1 GiB. A cycle that starts during a status poll no longer turns away the poll's read of the epics or the tickets. Where the host still turns a connection of `tehasbot status`, or of another console command, away unread, the command asks once more after two seconds (tehas-app/tehas-factory#5719).
- `tehas limit clear` asks for a poll whenever it took a limit off, and `tehas drain` when it wrote its limit, so `tehas status` shows the change at once; before, a clear asked for one only while work waited, and the status kept the old limit line until the next timed poll. The poll now runs health once it has published its own report, so the first poll after a clear no longer shows the old "draining" slice line (tehas-app/tehas-factory#5735).
- `tehas dispatch` and `tehasbot dispatch` that find another poll holding the dispatcher's lock say `another poll holds the dispatcher's lock` on standard error and exit 0, where only a dry run said it and any other poll ended with no word. The timer's poll writes the same line to `~/tehas/logs/dispatch.log` when it finds the lock held (tehas-app/tehas-factory#5709).
- A sign-in through the plugin gate for a name that is not pinned, is turned off, is not ready or has no view granted answers 404 with a page that says no plugin of that name is served here, where it answered an empty 404 for a name that is not pinned or is turned off, and sent the browser on into the sign-in for a pinned plugin with no view to serve. The manual says what the sign-in needs: the gate starts only with `TEHAS_DOMAIN`, `TEHAS_REPO` and `TEHAS_PLUGIN_ACCESS` set, whether or not a view is granted; a sign-in starts only from the view of a pinned, ready plugin; and only accounts that can see the adapter's app can sign in, so with the private app `tehas setup --new-app` makes, a person outside the account that owns it, an outside collaborator among them, gets GitHub's 404 page. The reference plugin's repository is private, and the manual points at the public hoststats plugin to try a view (tehas-app/tehas-factory#5708).
- A host token the app minted in the command itself, because no adapter host took the call, is no longer handed out for the rest of its hour once an adapter host is there. Before each hand-out of such a token, the command asks the adapter host once where a socket directory is set; when the host answers, its token replaces the kept one and the line about the wide token stops. This is the road of a first `tehas setup`, which runs before root's `bootstrap.sh plugins` step, and of a host updated from 2.1 before its adapter host is set up (tehas-app/tehas-factory#5697).
- `tehas update` and `install.sh` no longer leave the app's token in their environment after recording the account ids. The record lends the token to the adapter's child alone, so the finisher, `install.sh` and the tools they start no longer inherit `GH_TOKEN` or `TEHAS_GH_TOKEN` with a token of the app (tehas-app/tehas-factory#5700).
- The sandbox base and image fetch their apt packages over https. ubuntu's own sources name plain http, where a package changed on the way reached apt with the wrong sum and failed the build as a hash mismatch, however often it was tried. The base now installs `ca-certificates` alone over http, which the archive's signed index still checks, then moves the archive and security sources to https for every later apt step, those of an instance's `sandbox.Dockerfile` included. The packages and their versions are the ones the distribution gives, as before (tehas-app/tehas-factory#5763).
- The sandbox build tries Playwright's install of the browsers' system packages once more after 30 seconds when it fails, as it already does for its apt steps, and says so on a line of its own. One hash mismatch from an Ubuntu mirror caught mid-sync no longer fails `tehas setup` (tehas-app/tehas-factory#5730).
- `bootstrap.sh root` and `bootstrap.sh clock` try `apt-get update` and `apt-get install` once more after 30 seconds when they fail, and say so on a line of their own (tehas-app/tehas-factory#5730).
- `bootstrap.sh user` tries a release archive or file it downloads by checksum (Node, jq, tsc, Bun, `rustup-init`, the codebase-memory installer) once more after 30 seconds when the download breaks, and says so on a line of its own; so do `npm ci` of each pinned npm tree, `cargo install` of `vipune` and `oo`, the codebase-memory installer's own download, and the fetches of the pi-rukas clone. A file that does not match its checksum in `host/versions.env` is still refused at once. npm, cargo and the codebase-memory installer check their downloads themselves, and a refusal there is run once more like any other failure (tehas-app/tehas-factory#5730).
- `./bootstrap.sh user` runs pi-rukas's installer with no Docker daemon to reach, so the installer no longer pulls `ghcr.io/trail-openers/pi-rukas:latest`, an unpinned image tehas never runs, nor builds it for 10 to 30 minutes when the pull fails. The extension and skills it links into `~/.pi/agent` are as before (tehas-app/tehas-factory#5712).
- The sandbox image names its pinned pi to pi-rukas with `PI_ENSEMBLE_PI_BIN=/usr/local/bin/pi`, so cycle logs no longer carry `pi-binary-resolve: WARNING` about a pi taken from `PATH`. The pi is the same one as before; the next sandbox build brings the setting (tehas-app/tehas-factory#5716).
- With an upstream named, `tehas labels` pins a granting label that was missing when the pins were made, once the industry makes it and runs `tehas labels` again: a label with no pin that the adapter says was created within a minute of the run is pinned as one the run made. A label made earlier with no pin is still named and refused, since it could be another label renamed to the name (tehas-app/tehas-factory#5724).
- Behind an adapter upstream, a git identity with only `user.name` or only `user.email` set no longer passes the record of account ids, by install.sh, `tehas update` and `tehas update --pending`, to stop the first cycle with "git user.name and user.email are not set". The record names the half that is missing, writes nothing and ends 78: set that half with `git config --global`, or unset the other one to have the bot's identity written (tehas-app/tehas-factory#5725).
- Under `tehas update --pending`, a mint the adapter host refused now ends 78 and names the refusal, as a plain `tehas update` does. Only an adapter host that does not answer yet ends 75 (tehas-app/tehas-factory#5725).
- `tehas update --pending` behind an adapter upstream settles on a host with no bot login, neither a `TEHAS_BOT_LOGIN` line nor `state/github/login`: the bot owes no id then, so with the ids of the logins that are set on record it runs the recorded follow-ups offline, asks the adapter host for nothing, and ends 0 when they pass. Before, every run tried to mint a token for the bot's id, ended 75 or 78, and never ran the follow-ups. A host with a bot login whose id is not on record still records it first (tehas-app/tehas-factory#5764).
- The manual's features page says what still holds an issue through the GitHub plugin: an edited comment, a `Start #N on <word>` comment and an issue of more than 100 comments no longer do; a comment whose edit history does not match its text, a read of every comment past 1000 of them, and a read of a comment's whole history past 100 edits still do (tehas-app/tehas-factory#5100).
- The manual's contract now says that `tehas labels` also exits 1 when a label is missing from the repository with an upstream named, or when the labels could not be read. The adapter app page says how to delete and make again a `tehas:` label with an upstream named, and `tehas help labels` names the upstream settings the command reads (tehas-app/tehas-factory#5724).
- The page on a new project says what a repository with no CI puts in its `AGENTS.md`: `This repository has no CI: a pull request with no checks has passed its checks.`, a hint the cycle's agent reads in its ci step, where the pi-rukas 1.0 the factory follows may take an empty list of checks for a failure and park the cycle with `CI failed 2 times in a row`. It says too that such a pull request can be merged as it is, and that a reply to the park comment with one of its retries starts the issue again. The known issue stays while the factory follows pi-rukas 1.0 (tehas-app/tehas-factory#5698).
- The known issue of v2.2.0 that `systemctl --failed` lists `tehas-op-<id>.service` after root's step does not hold for an install from a release: no release carries the operator's program, so its unit is skipped, not started, and is not listed as failed. The bootstrap page says so (tehas-app/tehas-factory#5689).
- The known issue of v2.2.0-rc.1 for a factory behind an industry earlier than v2.2.0-rc.1 now says that no label starts a cycle with no label pins; a `tehas start` approval on the host still starts one (tehas-app/tehas-factory#5725).
- The plugin laws that `scripts/plugin-laws.sh` and the `plugin-laws` workflow run on the packaged GitHub plugin run green on v2.0.2. The law of an author's relation on a pull request now runs and passes; the laws still not run name the ticket each waits on, the recordings of a cited marker's comment and of an edit of a body whose markers stand amid its text (tehas-app/tehas-plugin-github#347) among them (tehas-app/tehas-factory#5158).
- The release gate runs its part on the speed lane as three jobs that stand alone: `verify` runs `scripts/verify.sh`, `adapter` holds the pinned adapter component to this world, and `image` builds the sandbox images and makes a smoke run of them. A red job is run again alone with `gh run rerun <run> --failed`, so a red image build no longer runs the tests again, and `scripts/tag-release.sh` takes the run once the rerun is green. The full log of a red `verify` is kept per attempt, as `verify-log-<attempt>` (tehas-app/tehas-factory#5766).
- `scripts/tag-release.sh` takes a release gate run only when it was started from the branch it tags, `main` for a release candidate or a final. A green run started from another branch, whose workflow file could be any, no longer gates a tag; `TEHAS_GATE_RUN=<run id>` names one such run that may (tehas-app/tehas-factory#5766).
- The workspace's tests no longer ask the machine's resolver or reach the network: each program a test starts, and each test that asks the direct path's names itself, gets the tests' resolver, the attachment checker is given it too, and the git they run gets a mail address. The update tests that run the real install.sh answer the pi-rukas tags themselves instead of reading GitHub, so they pass on a host with no network. The tests run the same on a host whose resolver is slow or drops answers. `cargo xtask resolver-check` runs the tests under strace and names each test that still asks (tehas-app/tehas-factory#5771).
- `scripts/test.sh` gives `test/bootstrap_plugins_test.sh`, `test/install_first_test.sh`, `test/install_release_test.sh` and `test/setup_test.sh` a time limit of their own, twice that of the other test files. In a full gate on a busy machine they ran out of time with nothing hanging. A file that hangs is still stopped, and its `timed out` line names the limit that applied. A set `TEHAS_TEST_FILE_TIMEOUT` holds for every file as before (tehas-app/tehas-factory#5792).
- `scripts/verify.sh --changed` no longer falls back to the full gate only because cargo's cache lacks a locked crate, as on a fresh runner or after a change adds one. `scripts/select-tests.sh` fetches the locked crates once when its offline build fails and builds again, as `scripts/test.sh` does. A fetch that fails still ends in the full gate, and the output says that cargo could not fetch (tehas-app/tehas-factory#5791).
- `scripts/verify.sh` holds the tests' scratch to the length a socket's path leaves it on every road, not only when `/tmp` is on another file system than the build. A long `TMPDIR` on the build's file system is left for a short base (`/tmp`, then `HOME`, then beside the build), and when none fits the gate stops at once and names the length, where two socket laws failed before with `path must be shorter than SUN_LEN`. Outside the gate, under a `TMPDIR` too long for a law's socket, the root of the test directories and the update laws' fake child host move to `/tmp` (tehas-app/tehas-factory#5746).
- The law that a long run of token starts is read in time holds the processor time of its scan to 10 s, where it held the wall-clock time to 2 s and failed on a loaded build machine. Time spent waiting for a processor is not in it, and a linear scan takes about half a second of it. A scan that reads the text again for each token start takes minutes of it, so the law still catches one. The laws that time their own work run one at a time among themselves, beside the rest of the tests. It was a fault of the tests alone; no product code changed (tehas-app/tehas-factory#5755).
- Three more laws of linear time, that a full watch reads a large answer in one pass and that a text of many nested searches, or of many searches of their own variables, is made in bounded time, held their work under 1 s of wall-clock time. Each now holds a large case against a small one timed beside it, so a loaded machine slows both alike, and a scan per token or per search still breaks the law (tehas-app/tehas-factory#5755).

### Known issues

- The known issues of the GitHub plugin v2.0.2 hold for this release too, but for two: the one on a list of issues that names no milestone, which tehas cured in v2.2.0, and the one that an issue with a history too long to read is left out of the poll. This release reads such an issue from its labels (tehas-app/tehas-factory#5657).
- If GitHub's answer to an issue an agent opened was lost, a later cycle can open the same issue again. Look for the title before you start the issue again (tehas-app/tehas-factory#5656).
- When no cycle may start, `starts.json` and `tehas status` can say an issue is held by the limit although it would not start with room either, for example because its label does not count. There is nothing to do (tehas-app/tehas-factory#5714).
- On a very slow disk an analytics event can be lost; the log has a WARN line. There is nothing to do (tehas-app/tehas-factory#5573).
- A closed issue may keep its state label for one poll longer. There is nothing to do (tehas-app/tehas-factory#5674).
- When GitHub refuses a read for a reason of its own, the status may say `an input is not valid`; nothing is wrong with your settings (tehas-app/tehas-factory#5669).
- A long hash glued to a word ending in `sk-`, such as `disk-`, is hidden in logs as a key would be. There is nothing to do (tehas-app/tehas-factory#5690).
- For a few seconds after the adapter host starts, a command may say the adapter is not reachable; run it again (tehas-app/tehas-factory#5734).
- An issue is held when GitHub's edit history of one of its comments does not match the comment's text. Where a start is approved by a comment, an issue with more than 1000 comments is held too. The poll names such issues, and stops early when more than five are held (tehas-app/tehas-factory#5100).
- No work starts on an open issue whose own history of label and title changes cannot be read whole; the poll says why. This is on purpose, since nothing shows who set its labels. Close that issue, and open a new one for its work.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` they are left out, and the issue says so. Those of a public repository arrive (tehas-app/tehas-plugin-github#331).
- In a repository with no CI, the ci step of the cycle's agent may read the empty list of checks as a failure and end the cycle at the ci retry cap, whose handoff says `CI failed 2 times in a row`, though nothing failed. This stays while the factory follows pi-rukas 1.0. The pull request can be merged by a person, or a reply to the park comment with one of the retries it offers starts the issue again. The manual's page on a new project gives a line for `AGENTS.md` that helps.
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear` (tehas-app/tehas-factory#5688).
- Signing in on a plugin's view works only for people who can see the GitHub App, which is private when `tehas setup --new-app` made it: a person outside the account that owns it, an outside collaborator among them, gets GitHub's 404 page. This is GitHub's rule for a private App.
- A host that reaches GitHub through a proxy alone cannot take tehas 2.2. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update from 2.1 stops before it changes anything (tehas-app/tehas-factory#5659).
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- Where a read of the queue fails in any way but a refusal of its input, such as an answer cut at its bound, a rate limit, or a token that is signed out or may not read, `tehas status` and the health line say that the adapter did not answer, and `checks.queue.staleWhy` is left out (tehas-app/tehas-factory#5664).
- A few messages still say GitHub where the adapter answered or failed to answer, such as the dispatcher's `ERROR: GitHub did not answer for pull request #<pr> of <repo>` (tehas-app/tehas-factory#5671).
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5666).
  - The checks of `tehas setup` and of the App, the signing of the login, the three pins and the release manifest sign with the App's key in the program itself, and so does the mint of a host that has no adapter host yet, as at a first `tehas setup` (tehas-app/tehas-factory#5658). Behind an industry, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638).
  - Git fetches and pushes with its token from `tehasbot git-credential`, and so does the build of the sandbox image (tehas-app/tehas-factory#5687).
- Behind an industry earlier than v2.2.0-rc.1, nothing pins the labels of a factory the industry made, so no label starts a cycle; the dispatcher says `no label pins in state/labels: run tehas labels` on every poll. Run `tehas labels` once as the tehas user, after the industry has made the labels.
- The record of which calls of the GitHub plugin work against GitHub is made anew from a run with the plugin v2.0.2, which this release pins, in a later release (tehas-app/tehas-factory#5686). Until then the record is the one of 2026-12-20, made with an earlier version of the plugin: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand.
- The plugin laws run green on the packaged GitHub plugin v2.0.2, but not every law runs: those whose requests are not recorded are listed as not run, each with its ticket (tehas-app/tehas-plugin-github#340, tehas-app/tehas-plugin-github#341, tehas-app/tehas-plugin-github#342, tehas-app/tehas-plugin-github#343, tehas-app/tehas-plugin-github#346, tehas-app/tehas-plugin-github#347, tehas-app/tehas-factory#4606).
- The check that GitHub runs on a change to tehas can end red on a slow runner by time alone, with no test failed (tehas-app/tehas-factory#5580). A release is held to the whole check on a faster machine of the project and to the release gate.
- On a host with industry, `sudo industry factory upgrade <project>` stops with "permission denied", before it changes anything, for a factory behind the gateway whose client certificate and key only root can read. Step 3 of the Adopter action of tehas-app/tehas-industry v2.2.1 gives the two commands that cure it (tehas-app/tehas-industry#3256).

### Adopter action

On a factory that an industry runs, do none of these steps by hand, but for the one on a half-set git identity: upgrade the industry to v2.2.1 first, and follow its notes, where `sudo industry factory upgrade <project>` does the rest.

From v2.2.1-rc.1: the program is the same, so `tehas update` alone is enough.

From v2.2.0, before the update, as the tehas user:

- If your `sandbox.Dockerfile` rewrites Ubuntu's sources, for example with a `sed` on `http://archive.ubuntu.com`, match `https://` now. A proxy it sets for apt must let https through to `archive.ubuntu.com` and `security.ubuntu.com` (tehas-app/tehas-factory#5763).
- If a firewall of your own limits what the host reaches, allow both names on port 443. Port 80 to them stays needed for the first step of a sandbox build (tehas-app/tehas-factory#5763).
- A host that serves a project whose name begins with a dot, such as `.github`, or ends in `.lock` may update now. The notes of v2.2.0 told it to wait (tehas-app/tehas-plugin-github#310).

The update, as the tehas user:

- End your development sessions first, and any `tehas plan` you started by hand, then drain:

  ```
  tehas drain --wait 3600
  ```

- If `TEHAS_EGRESS_HOSTS` in `instance.env` names `archive.ubuntu.com:80` or `security.ubuntu.com:80`, take the `:80` off now, while nothing runs: a name with no port is allowed on port 443, and a changed list restarts the proxy, which cuts the connections through it. The setting is for the containers of the cycles and sessions; the build of the image does not go through it (tehas-app/tehas-factory#5763).
- Then update:

  ```
  tehas update --to v2.2.1
  ```

  The sandbox image is built once more, its base and the layer on top. If the update says that the sandbox step is not done, run `tehas update --pending` before `tehas limit clear`.
- Root has one step to run after the update, since the unit of the adapter host changed. `tehas update` prints it with the names of your host filled in:

  ```
  sudo git -C /opt/tehas fetch --tags origin
  sudo git -C /opt/tehas checkout --detach v2.2.1 && sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>
  ```

  A line under it speaks of a reboot or `loginctl terminate-user`. A host that comes from v2.2.0 needs neither, since its user has the group already.

  To see that it worked, run `systemctl show tehas-ad-<id>.service -p MemoryMax`, with the instance's id, the name of its file in `/etc/tehas/instances`: it says `MemoryMax=2147483648`. Until the step is run, the host serves its 16 connections under the 1 GiB of the old unit (tehas-app/tehas-factory#5719).
- Then run `tehas adapter check`, which ends 0, and `tehas limit clear` to let work start again after the drain.
- On a factory behind an industry, if install.sh or `tehas update` stops and names a half-set git identity, set the missing half with `git config --global`, or unset the half that is set, as the tehas user, and run the command again (tehas-app/tehas-factory#5725).

After the update:

- A host set up before keeps an image it never uses. Once no container uses it, remove it with `docker image rm ghcr.io/trail-openers/pi-rukas:latest`, unless `PI_ENSEMBLE_IMAGE` names it (tehas-app/tehas-factory#5712).

The way back to v2.2.0, as the tehas user, on the same data. Do not go back on a host that serves a project whose name begins with a dot or ends in `.lock`: v2.2.0 cannot give it a token (tehas-app/tehas-plugin-github#310).

- End your development sessions first, and any `tehas plan` you started by hand, then run `tehas drain --wait 3600`.
- If you took a `:80` off in `TEHAS_EGRESS_HOSTS`, put it back now, before the update: the containers of v2.2.0 fetch the packages of Ubuntu over http. The build of the image does not go through that list.
- If you changed your `sandbox.Dockerfile` for https, put its old lines back too: the image of v2.2.0 names Ubuntu's sources over http.
- Then run:

  ```
  tehas update --to v2.2.0
  tehas adapter check
  tehas limit clear
  ```

  To stay on v2.2.0, make the file `~/tehas/state/update-hold`; without it the next `tehas update` moves the host up again. Root's newer unit of the adapter host may stay.

From 2.1: follow the Adopter action of v2.2.0 in this changelog, with `v2.2.1` in place of `v2.2.0` in its commands, and leave out what it says on projects whose name begins with a dot or ends in `.lock`. The lines above on https, on `TEHAS_EGRESS_HOSTS` and on the old image hold too.

## v2.2.0 (2026-12-23)

tehas 2.2 reaches GitHub through the GitHub plugin. The factory's programs read and write issues, pull requests and releases through the adapter host, a program of the factory on your host, and the GitHub plugin v2.0.0 that comes with the release. The GitHub code built into tehas is gone, and tehas puts no `gh` on the host. Tokens are asked of the adapter host, and no container holds one in its environment. What was named github is named adapter, and the old names work until 2.3. The update from 2.1 is refused while work runs, so drain first, and root has one step to run after it; there is no way back on the same data. A few things still ask GitHub directly; the known issues list them. The release holds v2.1.7.

### Changes

What 2.2 changes from 2.1.x:

- The GitHub code built into tehas is gone. The dispatcher, the cycles' supervisor, the status run and the planning turns read and write GitHub through the adapter host, and none of them falls back to `gh`. Where the adapter host does not run, no work starts, and the line says what to set up (tehas-app/tehas-factory#5448, tehas-app/tehas-factory#5224, tehas-app/tehas-factory#5522).
- The release brings the GitHub plugin v2.0.0, the plugin's release for tehas 2.2, and checks it before it installs anything. There is nothing to fetch by hand (tehas-app/tehas-factory#4792, tehas-app/tehas-factory#5685, tehas-app/tehas-factory#5102, tehas-app/tehas-factory#5531). The plugin reads each pull request of the changes delta with its body and the issues that body says it closes, so the MCP ticket tools show a pull request's body and the issues it closes, and a search finds text in it (tehas-app/tehas-plugin-github#333). A marker a person writes in a comment on an issue, such as a blocked marker naming its blockers, is seen by every reader of the ticket's comments (tehas-app/tehas-plugin-github#335). The source archive of a commit is asked in the form GitHub takes (tehas-app/tehas-plugin-github#336). A GraphQL answer in which GitHub ran nothing and said why, with errors and no data, such as one past GitHub's page limit, is told as GitHub's refusal, and in the open work an issue whose own read is refused answers that refusal (tehas-app/tehas-plugin-github#323). A blueprint's body that was read and given back with a change is edited (tehas-app/tehas-plugin-github#325). Its tests replay what GitHub answered for a repository seeded for the factory's port laws (tehas-app/tehas-plugin-github#324). Its own notes have the whole list.
- An open issue with a long history of label and title changes does not stop the dispatcher: its history is read apart, after the queue. An issue whose history is past the limit of that read is left out of the poll, whose log line begins `skip #<n>: it could not be read this poll`, and nothing of it is started, stopped or written to; the other issues go on (tehas-app/tehas-plugin-github#316). See Known issues.
- A project of any size is read to its end, a pull request with more than 100 changed files is read whole, and a pull request can be opened with its files (tehas-app/tehas-plugin-github#300, tehas-app/tehas-plugin-github#301, tehas-app/tehas-plugin-github#304, tehas-app/tehas-factory#5609).
- A bad version of a plugin is withdrawn by a patch release of tehas that pins a fixed version, as the manual's page on releases says under "Withdrawing a plugin version" (tehas-app/tehas-factory#5598).
- tehas puts no `gh` on the host. The shim at `~/tehas/shim/gh` is gone, `env.sh` puts no shim on `PATH`, on a read-only instance either, and `bootstrap.sh user` installs no `gh` and `bootstrap.sh check` has no row for it. The update removes `~/tehas/shim`. It leaves the `~/tehas/bin/gh` an older `bootstrap.sh` put there, for a version before 2.2 that `tehas update --to` goes back to runs it. `env.sh` puts `~/tehas/bin` first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls. Run a `gh` of your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2. A `gh` you run on the host acts with your own login; the host's git still acts as the App through `tehasbot git-credential` (tehas-app/tehas-factory#5181).
- The host's own git gets its token for the code host from tehas, through `tehasbot git-credential`, and no longer runs `gh` for it. It answers for that one site alone, whatever the case of its letters, and the token is in no argument and no log. A git config of yours that sets `credential.useHttpPath` leaves git without a login there (tehas-app/tehas-factory#5181).
- No container has a GitHub token in its environment. Git and `gh` in a cycle's container read it from a folder mounted read-only at `/run/tehas/adapter`. The sandbox image has no `gh` of its own: the `gh` in a container is the one in the kit of the GitHub plugin, and the build checks that each program of the kit runs in the image (tehas-app/tehas-factory#5203, tehas-app/tehas-factory#5181).
- `gh issue create`, `edit` and `comment` in the container of a cycle go to the host, which writes for the agent. What the host cannot carry, a label for example, is refused in one line that names `tehas-ask` (tehas-app/tehas-factory#5569). The host refuses a second create of a title while an earlier create of it may have opened the issue and its end is not known, and lets it through once that create is found or known not made (tehas-app/tehas-factory#5640).
- `console ids record`, which `install.sh` and `tehas update` run, asks the ids of the accounts only of the adapter program, the release's own or the one in `~/tehas/libexec`, and never of `gh`. Where neither stands it stops with 78, records nothing and names the cure: install the adapter host, which a release install puts in `libexec/tehas-adapter`. So an install from a checkout into a home where no release install put the adapter stops before its first copy (tehas-app/tehas-factory#5522).
- A `GH_TOKEN` line in `instance.env` stops every command with 78, as one in `~/.config/tehas/env` does, and the refusal names the file, so no command acts with it in the App's place (tehas-app/tehas-factory#5568).
- `tehas setup` runs `install.sh` before the product clone while the first install is owed, and no longer because `~/tehas/shim/gh` is missing, and an upstream run no longer needs the shim (tehas-app/tehas-factory#5181).
- What was called github is called adapter: `tehas github check` is `tehas adapter check`, `tehasbot github-token` is `tehasbot adapter-token`, the settings `TEHAS_GITHUB_*` are `TEHAS_ADAPTER_*`, and the files `github-app.*` of the config folder are `adapter-app.*`. Every old name is read until 2.3, with one notice that names the new one. Where both stand, the new name wins (tehas-app/tehas-factory#5183).
- `tehas github writes` is gone. It ends with exit 1 and says why: the factory no longer keeps a list of the writes of a `gh` shim (tehas-app/tehas-factory#5183).
- `TEHAS_ADAPTER` takes the name of the default adapter, `github`, which does what leaving the line out does, and `off` and `0` load as unset, as in v2.1.2. Every other value is refused with a line that names the one it takes (tehas-app/tehas-factory#5094).
- `checks.adapter` of the health report carries the failed calls of the last ten minutes, which stood in `checks.github`; a health file of an older release is still read (tehas-app/tehas-factory#5184). The last poll in `tehas api --json` gains an `adapter` figure, the calls made through the adapter (tehas-app/tehas-factory#5185). `tehas status` shows the number of calls of the last poll as `calls`, and `tehas api` prints it under that name; the old name `gh` stays beside it there with the same figure for all of 2.x (tehas-app/tehas-factory#5251).
- The help texts, the dashboard, the front pages, the example instance and the messages of the install scripts name the adapter, the adapter's app and the code host where they named GitHub or its App, and leave the provider out where it adds nothing; the verbs, flags and settings are as they were. Two printed messages changed: `bootstrap.sh plugins` without a repository says `no call of this instance reaches the code host` where it said `reaches GitHub`, and `host/release/get` stops with `could not ask github.com for the newest release of <repo>` where it said `could not ask GitHub` (tehas-app/tehas-factory#5254).
- Console and MCP messages that named GitHub or its App name the adapter, the adapter's app or a login instead, or leave the provider out: `GitHub did not answer for #<n>: <reason>` became `the adapter did not answer for #<n>: <reason>` (`tehas start`); `queue     stale: <what> kept from an earlier read, GitHub did not answer` became `queue     stale: <what> kept from an earlier read, the adapter did not answer` (`tehas status`); `main: GitHub did not say what the default branch is at, left as it is` became `main: the adapter did not say what the default branch is at, left as it is`, `#<n>: no answer from GitHub, kept` became `#<n>: no answer from the adapter, kept` and `GitHub does not show <repo>; nothing was swept by its word` became `the adapter does not show <repo>; nothing was swept by its word` (the preview run and sweep); `--by is not a GitHub login: <login>` became `--by is not a login: <login>` (`tehas answer`); `--login needs a GitHub login` became `--login needs a login`, `not a GitHub login: the word after --login names none` became `not a login: the word after --login names none` and `tehas dev: acts on GitHub as <login>, with the token its caller keeps fresh` became `tehas dev: acts as <login>, with the token its caller keeps fresh` (`tehas dev`); `not a GitHub login: the word given in its place names none` became `not a login: the word given in its place names none` and `the <label> entry names no such kind: a person brings only a user token of an App that expires` became `the <label> entry names no such kind: a person brings only a user token of the adapter's app that expires` (the login token check); the MCP descriptions `The issue on GitHub. Left out without a valid repo.`, `The pull request on GitHub. Left out without a pull request or a valid repo.`, `Its pull request on GitHub. Left out without a pull request or a valid repo.` and `Its link on GitHub.` became `The issue. Left out without a valid repo.`, `The pull request. Left out without a pull request or a valid repo.`, `Its pull request. Left out without a pull request or a valid repo.` and `Its link.` (tehas-app/tehas-factory#5253).
- The messages of the setup, the update, the health line, the token, the record of the user ids, the load of the settings, the store and the plugin gate name the adapter, the adapter's app, the code host or github.com where they named GitHub or its App, and leave the provider out where it adds nothing; the verbs, flags and settings are as they were. The health line's two warnings changed: `The queue snapshot is <age> old: GitHub did not answer the last polls.` became `The queue snapshot is <age> old: the adapter did not answer the last polls.`, and `GitHub failed <n> calls in the last <m> min, the last: ...` became `The adapter failed <n> calls in the last <m> min, the last: ...`; its `The App's install needs Contents write on the product repository.` became `The install of the adapter's app needs Contents write on the product repository.`. The setup and the token: `tehas: the GitHub App is not installed on <repo>; ...` became `tehas: the adapter's app is not installed on <repo>; ...`; `tehas: GitHub did not give the app a token for installation <id> on <repo>; if <repo> was renamed on GitHub, set TEHAS_REPO to its new name` became `tehas: the code host did not give the app a token for installation <id> on <repo>; if <repo> was renamed, set TEHAS_REPO to its new name`; `tehas: another command is making the GitHub token` became `tehas: another command is making the adapter token`; `tehas: GitHub answers the token for <id>, not for <pin> (...)` became `tehas: the token was minted for <id>, not for <pin> (...)`; `could not ask GitHub whether <owner> is an organisation ...` became `could not ask the adapter whether <owner> is an organisation ...`; and the refusal of a setting that is no longer used says `the factory acts as the adapter's app` where it said `the factory acts as a GitHub App`. The record of the user ids: `no GitHub token for the app, so no user id was recorded` became `no adapter token for the app, so no user id was recorded`, `tehas: the login <login> does not resolve to a GitHub account; ...` became `tehas: the login <login> does not resolve to an account; ...`, and `tehas: GitHub could not be asked for the user id of <login>...` became `tehas: the user id of <login> could not be read...`. The line that says a plugins run is owed, from the token, the setup, the update and `install.sh`, says `no call of the factory reaches the adapter` where it said `reaches GitHub`. The plugin gate says `the sign-in needs the client id and secret of the adapter's app` where it said `the sign-in needs the GitHub App's client id and secret`, and the store's `--by` and `--by-id` say `is a login` and `is a user id` where they said `is a GitHub login` and `is a GitHub user id` (tehas-app/tehas-factory#5253).
- One program asks for tokens, `tehasbot adapter-token`, with one row for each use: `--cycle`, `--session`, `--read`, and the host's own without a word. `--access`, `--release` and `--login` are gone and answer what to use instead. Without an industry it asks the adapter host for each new token, for the repository, the use and the project asked; a token that is not for them is dropped and nothing is kept. The host's own token, the one the dispatcher and the console act with, is minted by the adapter host for `TEHAS_REPO`, with the permissions of the GitHub plugin's `full` row that the installation holds, and the mint is refused, and says so, when the installation lacks Contents, Issues or Pull requests write. Where no adapter host takes the call, as on a host updated from 2.1, the App makes the token in this process, and a line on standard error says why; where the adapter host took the call and failed, the command ends with exit 1 and its line (tehas-app/tehas-factory#5226).
- Without an industry, a cycle's socket that stands but does not take the call, such as one the user may not open, ends `tehasbot adapter-token` with exit 1 and the socket's own words, and the App does not mint the token in this process then (tehas-app/tehas-factory#5638).
- Behind an industry, the token of a cycle, a planning turn and a session, and the host's own token, are asked of the adapter host's credential port, as without an industry. Its answer names the project and the project's id that the industry gave, and `tehasbot adapter-token` drops a token for another repository, or for an id other than the one on record, with exit 1, and keeps nothing. Where the state store cannot answer the id on record, the token is dropped too, with exit 1 and the store's own line (tehas-app/tehas-factory#5638).
- Behind an upstream, a call for a token, for the facts of the App or for a sign-in reads forbidden when the App is not installed on the project or may not do what is asked, and `tehasbot adapter-token --cycle` says which of the two it is and what to do. Other calls tell the two apart in the same way (tehas-app/tehas-factory#5495).
- What an account may do on the project is read by the factory itself. The plugin's word can lower the answer and never raise it, so a mistake in a plugin cannot let a stranger start work (tehas-app/tehas-factory#5243).
- What is done as a person goes out under that person's own token, and only on the project of the factory (tehas-app/tehas-factory#5591).
- The files attached to an issue come down through the adapter host. GitHub is asked which files the issue holds, only those are fetched, a file is fetched by its real name, `Cargo.lock` or `.env.example` too, and the program that hands them to the agent holds no token (tehas-app/tehas-factory#5486, tehas-app/tehas-factory#5578, tehas-app/tehas-plugin-github#295). With `TEHAS_WORK_IMAGES=on`, a picture over the limit of 10 MB is left out and named with its reason, as in 2.1, and so is a text file or an archive over its limit.
- An issue is no longer held because one of its comments was edited, or because it has more than 100 comments: the edits are read, and of a long thread the last 100 comments count (tehas-app/tehas-factory#5100).
- `tehas setup --new-app` makes the App, reads the App's own account and waits for its installation through the adapter host. Its key and secret are kept only as files for your account alone and are never printed. When the making fails, it says whether the code can be used again (tehas-app/tehas-factory#5240).
- `tehas setup` and `tehas init-product` run git with a token of their own for each call, and use nothing of your own git settings and no token of your environment. `tehas setup` asks the adapter host whether the person in `TEHAS_ASSIGNEE` can be assigned issues before it clones anything (tehas-app/tehas-factory#5560).
- A first install from a release package makes the labels of the project with the factory's own token (tehas-app/tehas-factory#5566).
- On a new host `tehas setup` ends with root's step when it is owed, also when only the instance's adapter host unit is missing, and starts no dispatcher before it was run. `tehas adapter check` names that unit beside its answers, prints the command of root's step for the version the host runs, and ends with 78 where that unit is missing and every answer of GitHub passed (tehas-app/tehas-factory#5605).
- The step that root owes after an update or a setup is printed once, as commands you can type as they stand, from root's own copy in `/opt/tehas`. A copy there that is not root's alone, or that was cloned from elsewhere, is named with what is wrong, and no command is printed for it (tehas-app/tehas-factory#5617). `tehas update` and `./install.sh` name root's step in a `later:` line when the installed unit of the adapter host is not the one of the version they installed.
- An install restarts the adapter host and waits up to half a minute for its answer. One that does not answer is a line that begins with `later:`, with the reason, and not a failed install (tehas-app/tehas-factory#5088).
- When the computer shuts down, the adapter host stops after the cycles of its user, so a cycle can report its end if it is done within the time the system gives it.
- The update from 2.1 is refused while a cycle or a planning turn runs, names the issue that still runs and installs nothing. `tehas update` asks the version it goes to, before it switches, whether that version reads this host's store: it says first when there is no way back on the same data, and on the way down it names the copy to go back on (tehas-app/tehas-factory#5088).
- An update from 2.1 that a full disk or a power cut stopped in the middle is finished by the next `tehas update`, except on a host that names an upstream, see Adopter action (tehas-app/tehas-factory#5625).
- A release from 2.2 on that does not carry its whole adapter is not installed without it: `tehas update` stops with 78 before it switches, and `install.sh` before its first copy, and both name the missing part and what to do. `tehas update --to` a version before 2.2 stops with 78 and changes nothing on a factory whose `instance.env` names an upstream, and names the way back in three steps; a factory that stands alone goes back as before, and the way back names the step that root owes after it (tehas-app/tehas-factory#5088).
- The release files have a second name, `tehas-factory-<version>-linux-x86_64.tar.gz`; the name of 2.1 stays beside it through 2.2 (tehas-app/tehas-factory#5399). `tehas update`, the first install and the installer inside a release hold a release's signature to the version and the file it was made for (tehas-app/tehas-factory#5229). The installer inside a release takes its files from the folder that `--from` names and downloads nothing itself; without `--from` it stops with 64 and names `host/release/get`, which downloads a release and installs it (tehas-app/tehas-factory#5089).
- `tehas update` can take its releases from a private repository: when `TEHAS_RELEASE_REPO` names a repository of the instance's own and the app is installed on it, the list and the download ride the app's own token, `--to` included. The token goes to GitHub's API host alone, and a redirect to the file store does not carry it. A repository the app is not on is still read as nobody, so it has to be public; behind an industry the release repository has to be public. Where even the read as nobody finds nothing, the update says so, names the cures, and changes nothing (tehas-app/tehas-factory#5622).
- `tehas update` keeps the token it reads a private release repository with together with the repository it was asked for. When `TEHAS_RELEASE_REPO` names another repository, the update asks a token for that one, rather than lend the kept token of the old one until it ran out (tehas-app/tehas-factory#5647).
- A command waits for the adapter host as long as the host may work on its call, about half a minute at most, so a slow answer of GitHub no longer ends as a timeout. A stop still ends a start or a poll at once. After a stop, each call of a cycle's report ends at its own bound, 20 seconds (`TEHAS_CYCLE_STOP_GH_WAIT`), and is tried once (tehas-app/tehas-factory#5621).
- This version takes no pi-rukas from 1.1 on, since it cannot build its sandbox image on one. An instance that sets `PI_RUKAS_FOLLOW=release`, `release:1`, or `release:1.1` or later is refused with 78 and the line to set, by the update before it switches, and by `install.sh`, `tehas setup` and the sandbox build, which refuse a line before 0.17 as well. `branch:` and `commit:` pass (tehas-app/tehas-factory#5626).
- When the site refuses a read of the queue, `tehas status`, the health line and `checks.queue.staleWhy` say it was refused, in the port's words, in place of `the adapter did not answer`. A read that did not answer or spent its budget still says `the adapter did not answer`. This is the part of v2.1.7 that 2.2 takes; GitHub's own error type is not shown (tehas-app/tehas-factory#5664). With the pinned GitHub plugin v2.0.0 this holds for a read that GitHub itself refuses in an answer with errors and no data, such as `EXCESSIVE_PAGINATION`, as for one the adapter host refuses before it is sent.
- A GraphQL read whose page size, its `first` or its `notes`, asks GitHub for more than 100 items a page is refused before it is sent, and the adapter's log line names the limit and the size asked. GitHub refuses such a query whole, which froze the queue on the 2.1 line (tehas-app/tehas-factory#5664).
- The demand a poll counts, `demand.waiting` in `tehas status --json` and `live/demand.json`, holds every issue the poll would start if there were room, read the way the start reads its approval: an issue approved with `tehas start` on the host, by an approval comment where `TEHAS_COMMENT_APPROVAL` is on, or by an allowed account's `tehas:blocked` whose blockers are all closed now counts, as one with an allowed account's `tehas:ready` did. A factory that industry manages gives such an issue a cycle, where it kept the limit at 0 and the issue never started. A `tehas:blocked` whose blocker is still open, a host approval whose title or text changed since, and the bot's own `tehas:ready` with no plan on record where the bot is the millwright, no longer count: the start path does not start them (tehas-app/tehas-factory#5713).
- An issue that the poll cannot read counts toward `TEHAS_MAX_AWAITING` only when the host knows a cycle or a pull request of it.
- `tehas status` asks for a part of the queue once more when GitHub does not answer for a moment, as long as the time of the run allows it (tehas-app/tehas-factory#5176). The `poll` line of `tehas status`, and `poll` in `tehas api --json`, count the writes of a poll, the labels of its tidy among them.
- The links in `tehas status`, `tehas history` and the plans come from what GitHub answers, not from a pattern in the text. A link that could not be read is left out (tehas-app/tehas-factory#5236).
- A failed call is told by its kind: a limit and until when, a refusal, or a site that does not answer. A request that got no answer is told as failed, never as an empty list (tehas-app/tehas-factory#5232, tehas-app/tehas-factory#5585).
- When a sandbox could not push, the dispatcher lets one start go once the record of it is ten minutes old, and that start asks again; if the push works, the queue goes on by itself. The dispatcher runs no check of its own any more, and the setting `TEHAS_PUSH_PROBE_CMD` is gone (tehas-app/tehas-factory#5231).
- An open issue with a sub-issue in another repository does not stop the dispatcher. A pull request of another repository that closed one of your issues does not stop the list of a milestone's issues or of the closed ones. In a repository with more than 1000 pull requests a retry with all its comments starts, and in one with more than 1000 open issues `tehas status` lists the work. A project with a long owner and name can be served (tehas-app/tehas-factory#5615).
- A running refresh on a pull request with a long history does not end the poll: its `tehas:refreshing` stays, the log says so once a poll, and the poll goes on.
- `TEHAS_TEXT_WAIT` is no longer spent on what a first call pays once. The connection to the adapter host, the addresses of the names its calls carry and the token are got before the wait begins, within the adapter host's own bounds, so a slow first connection, resolver or token no longer uses up the wait before the read of the issue's text is sent. When the start cannot read the issue, `tehas work` names the cause in three cases: no answer within the wait, an adapter host that could not be reached before the read was sent, and a read the adapter refused. In the other cases, such as a read that could not reach the site or an answer that could not be read, it says only `the issue could not be read for its text`, and the cause is in the line `tehas work: the read of the issue:` that it keeps in `work-<issue>-<stamp>.jsonl.err`, beside the cycle's log. Before, every failure to get ready for the read, and a read that could not reach the site, was said as `GitHub refused the read` (tehas-app/tehas-factory#5665).
- A cycle that ends while the adapter host is down, for example at a shutdown of the computer, or whose calls to GitHub cannot be prepared in time, keeps its true end: status, step, exit and park go on record instead of `lost`. The next poll tells the issue that end and asks the question of the park.
- The issue of a stopped cycle that waits for a person gets `needs-human-attention` before `tehas:running` comes off, and an issue that kept `tehas:running` is parked by the next poll. After `tehas stop` it can still end up with neither in two cases: the cycle's pull request was closed, or the cycle died with a pull request open. The log of a cycle says why a label change or a comment failed, for example `timed out before sending`.
- The draft pull request of a stopped cycle, and its comment on the issue, say that nothing in the draft is vouched for by the cycle's gate: the finish rebased the branch and ran no gate after that.
- A plan drafted by pi-rukas 1.0 or later can be made the issue's text, or filed as a new issue: tehas takes the planner's own form out (the lines `Descriptor:` and `Type:`, and the `Prior context inventory`) before it checks and shows the plan. In a `tehas:plan` session a plan with no open points starts its cycle without an answer, as the manual says.
- A `tehas:refine` session whose drafted plan has no `Later parts` section offers one answer more, **File as a new issue and close this one**, as `4`: replies `1`, `2` and `3` mean what they meant before. The millwright is refused this answer, as it is refused the end. When GitHub took the filing but its answer was lost, the next turn of the session finds the filed plan by its title and closes the original once, or says that nothing was filed and offers the answers again.
- Updating an issue from a drafted plan keeps the whole old text in its comment, and a `pi-spec v1` block that a person wrote stays in the issue (tehas-app/tehas-factory#5577). A reply in a planning session that links no file gets no comment.
- The MCP server gives links to issues and pull requests again. The adapter host made the MCP server's socket so that the login user, who holds the instance's group, could not open it, and the server left the links out of its answers. The socket is now made mode 0666, so the login user and the server's container both reach it; the adapter host still closes a connection of any account but the login user and root. The adapter host makes the socket anew when it starts (tehas-app/tehas-factory#5606).
- The health line of `tehas status` and `tehasbot health` no longer asks for `tehas update` about the sandbox image's instance layer on a host that has no `sandbox.Dockerfile` of its own. It read docker's mark of a missing label as a layer, while the update reads it as none and builds nothing, so the line never went away (tehas-app/tehas-factory#2713).
- `tehas setup` pins the granting labels it makes on the adapter's host in `~/tehas/state/labels`, as `tehas labels` does. A fresh setup on that road made the labels and left no pins, so the dispatcher counted no `tehas:ready` and no other granting label until a person ran `tehas labels`. A read of the labels that the adapter refuses now stops the step and says so (tehas-app/tehas-factory#5715).
- With an upstream named, `tehas labels` makes no label: the industry makes them. Industry v2.2.0-rc.1 and later run `tehas labels` on the host on create and upgrade; with an earlier industry, run `tehas labels` once as the tehas user. It names each label missing from the repository and pins, by the same rule, the granting labels it finds. On every road, a read of the labels that fails now fails `tehas labels` and pins nothing, where it went on and could write a file with no pins.
- The pages say who pins the labels: `tehas setup`, `tehas labels`, or the industry through `tehas labels`. The poll never pins; with no pins it says so on every poll, whatever room it has.
- A factory with an adapter upstream gets git's identity for its bot account when the ids of its accounts are recorded, by install.sh and by `tehas update`: the login of the `TEHAS_BOT_LOGIN` line and the id recorded for it. Before, no step set it, and the first work cycle stopped with "git user.name and user.email are not set". An identity that is set already is kept, before anything else is asked. Where git has none, a login or an id that is not there is named and nothing is written (tehas-app/tehas-factory#5720).
- `tehas update --pending` records the account ids a setup on the adapter upstream's road could not record because the token minting host did not answer yet, with the project pin that setup left owed, and gives git the bot's identity, keeping one git already has. With the ids on record it asks no mint, as before. While no token can be minted through the upstream, the host not answering or refusing, it ends 75, says the ids are still owed and to run it again, and runs no follow-up. It does the same for an allowed labeller added after setup whose id is not recorded yet, and a login whose id cannot be found ends it 78, as `tehas update` does. Without this, such a factory counted no allowed labeller and started no cycle (tehas-app/tehas-factory#5723).
- People can sign in to the plugins' views of a factory that stands behind an industry. The industry's gateway holds the App's client secret and trades the code (tehas-app/tehas-factory#5620).
- The adapter host holds each caller to the scope it names, on every socket. The socket for the agent's account (`TEHAS_ADAPTER_AGENT_UID`) also serves writes on pull requests: open, edit, label, unlabel, comment and close. It serves no merge, no version bump and no tag, and gives no token. With `TEHAS_ADAPTER_UPSTREAM` set, the calls of the agent's scope are sent to the upstream, with the repository's contents read only.
- A read-only instance (`TEHAS_READ_ONLY=on`) writes nothing to the code host, as in 2.1, and still reads. The `gh` in a cycle's container is the one the plugin brings, and on a read-only instance it refuses every call that may write by a rule of its own; a call it holds ends with exit 64 and a line that says why.
- A provider key (`sk-`, `sk-proj-`) in a log is hidden whole wherever it stands, also glued to a word, a number or another token, and tokens glued to one another are hidden whole, as in v2.1.5 and v2.1.6. The new form of GitHub's tokens is hidden whole, as the older form is, and the prefixes the mask knows come from the GitHub plugin's entry in the release. `console --mask` reads its input in pieces of about 1 MiB and holds less than 8 MiB of it at once (tehas-app/tehas-factory#5090).
- A plugin is never given these answer headers, whatever its vetted entry names: `set-cookie`, `set-cookie2`, `www-authenticate`, `proxy-authenticate`, `authentication-info`, `proxy-authentication-info`, `location`, `content-location`, `refresh` and any `tehas-` header (tehas-app/tehas-factory#5639).
- The record of served calls that `TEHAS_LIVE_CALLS` names is never written through a symbolic link: where a link stands at its name, no line is written there and the program says that the record could not be opened (tehas-app/tehas-factory#5648).
- The adapter host leaves an optional argument with no value out of a GitHub query instead of sending it as `null`. GitHub read a `null` milestone as "issues with no milestone", so a list of issues that named no milestone left out every issue that has one: the cleanup of closed running issues kept `tehas:running` on a closed issue with a milestone, and the status lists and the shipped mark missed such issues (tehas-app/tehas-factory#5729).
- For plugins: the plugin port has changed, see `host/docs/contract.md`. The release names in `api/plugins-hosts` the git hosts a plugin's library may be fetched from, and each signer in `api/plugins-signers` names the web address its certificate writes before the repository (tehas-app/tehas-factory#5087).
- The plugin laws, which `scripts/plugin-laws.sh` and the `plugin-laws` workflow run on the packaged GitHub plugin, read the recorded answers of the published GitHub plugin: each law takes its standing, its reviewers and its markers from the plugin's book, the replay serves the site's recorded refusals, and the laws that no recording serves are named as not run, each with its ticket. On the plugin v2.0.0 they run green. They lend the factory's token as core lends it and load the plugin against the shipped plugin entry, its origins included. They read the plugin from `TEHAS_PLUGIN_ADAPTER_WASM` and `TEHAS_PLUGIN_ADAPTER_RECORDED`; a run that still sets `TEHAS_PLUGIN_GITHUB_WASM` or `TEHAS_PLUGIN_GITHUB_RECORDED` fails and names the new name. A run fails, too, when the component or the recordings are missing (tehas-app/tehas-factory#5158, tehas-app/tehas-factory#5641).
- The release holds v2.1.7 in the form of 2.2, as the lines above on a refused read of the queue and on a GraphQL read of more than 100 items a page say. It holds the fixes of v2.1.2 to v2.1.6 as well, wasmtime 51.0.2 among them, but for those of the host's `gh` shim, which 2.2 does not have.

### Known issues

- The record of which calls of the GitHub plugin work against GitHub is made anew from a run with the plugin v2.0.0, which this release pins, in a later release (tehas-app/tehas-factory#5686). Until then the record is the one of 2026-12-20, made with an earlier version of the plugin: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand.
- Three calls in the industry's record are served by the plugin v2.0.0 and not yet dated by a run with it: `ticket-writes.wait-on` and `ticket-writes.stop-waiting`, now that the plugin reads a ticket's blocked marker, and `code-host.archive`, now that it asks GitHub for the source archive in the form GitHub takes. A fourth call, `tickets.filed-by`, is made from the workshop chat, which the test run of v2.2.0-rc.1 could not drive, so it left the industry record with that release and stays out of it for this one; it comes back, dated, when a later run serves it.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5666).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image (tehas-app/tehas-factory#5687).
- On a new install, `tehas setup` runs before root's `bootstrap.sh plugins` step, so the host's own token it makes is minted by the adapter's app in this process over every repository the app is installed on. Until that token ends, within the hour, each command it is handed prints a line that begins `tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call`, also after root's step; then the adapter host mints the next one and the line stops (tehas-app/tehas-factory#5658).
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638). The App's key is still read in the program itself and not by the adapter host alone: the checks of `tehas setup` and of the App, the signing of the login, the three pins and the release manifest sign with it there, and so does the mint of a host that has no adapter host (tehas-app/tehas-factory#5658).
- The known issues of the GitHub plugin v2.0.0 hold for this release too, but for the one on a list of issues that names no milestone, which this release cures.
- Where a read of the queue fails in any way but a refusal of its input, such as an answer cut at its bound, a rate limit, or a token that is signed out or may not read, `tehas status` and the health line say that the adapter did not answer, and `checks.queue.staleWhy` is left out. A read that GitHub refuses as not valid is said as refused, with the plugin v2.0.0 (tehas-app/tehas-factory#5664).
- A few messages still say GitHub where the adapter answered or failed to answer, such as the dispatcher's `ERROR: GitHub did not answer for pull request #<pr> of <repo>` (tehas-app/tehas-factory#5671).
- The plugin laws that `scripts/plugin-laws.sh` and the `plugin-laws` workflow run on the packaged GitHub plugin run green on v2.0.0, but not every law runs: the laws that the recordings of the plugin's book leave not run are listed as not run, each with the plugin's ticket for it (tehas-app/tehas-factory#5158). With the plugin v2.0.0, which this release pins, those tickets are tehas-app/tehas-plugin-github#339 to tehas-app/tehas-plugin-github#347.
- The shell tests' limit follows the speed of the machine, and nextest ends a test that hangs, but the check that GitHub runs on a change can still end red on a slow runner by time alone, with no test failed (tehas-app/tehas-factory#5580). A release is held to the whole check on a faster machine of the project and to the release gate.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work (tehas-app/tehas-factory#5657).
- Signing in on a plugin's view works only for people who can see the GitHub App, which is private when `tehas setup --new-app` made it: a person outside the account that owns it, an outside collaborator among them, gets GitHub's 404 page, and a sign-in started for a plugin that is not pinned and ready answers an empty 404 (tehas-app/tehas-factory#5708).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear` (tehas-app/tehas-factory#5688).
- In a repository with no CI, the ci step of the cycle's agent may read the empty list of checks as a failure and end the cycle at the ci retry cap, whose handoff says `CI failed 2 times in a row`, though nothing failed. The pull request stays as it is and can be merged by a person, or a reply to the park comment with one of the retries it offers starts the issue again (tehas-app/tehas-factory#5698).
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is (tehas-app/tehas-factory#5689).
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session` (tehas-app/tehas-factory#5657).
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive (tehas-app/tehas-plugin-github#331).
- With the GitHub plugin v2.0.0, which this release pins, a project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything (tehas-app/tehas-factory#5659).
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- A long run of letters and digits glued after a word that ends in sk-, such as disk- followed by a hash, is hidden as a key would be (tehas-app/tehas-factory#5690).
- `tehas dispatch` or `tehasbot dispatch` typed while another poll holds the dispatcher's lock ends 0 and prints nothing unless the poll that holds the lock has hung for more than half an hour, which it warns of once; the running poll does the work, and `tehas dispatch --dry-run` says that another poll holds the lock (tehas-app/tehas-factory#5709).
- After `tehas limit clear`, `tehas status` can show the old limit until the next timed poll when nothing waits, for the clear asks for no poll then, and the first poll after it still shows the old draining line. `tehas limit --json` shows the limit as it stands (tehas-app/tehas-factory#5735).
- The sandbox build retries its apt step once but not the step that installs the browsers' system packages, so one hash mismatch from an Ubuntu mirror there stops `tehas setup`, and an industry's create of a factory, with `the sandbox build failed (exit 1)`. Run it again (tehas-app/tehas-factory#5730). The apt steps fetch over plain http, so a package damaged on the way can fail its hash check also after the retries (tehas-app/tehas-factory#5763).
- Behind an industry, a factory whose labels were pinned while some granting labels were missing refuses a label the industry makes later, until a person adds its pin to `state/labels` (tehas-app/tehas-factory#5724).
- Behind an industry, a host on which git has only one of `user.name` and `user.email` keeps that half identity when its ids are recorded, and its first cycle stops with `git user.name and user.email are not set`. Set both, or neither (tehas-app/tehas-factory#5725).
- Behind an industry earlier than v2.2.0-rc.1, nothing pins the labels of a factory the industry made, so no `tehas:ready` is credited and no label starts a cycle; the dispatcher says `no label pins in state/labels: run tehas labels` on every poll. Run `tehas labels` once as the tehas user, after the industry has made the labels (tehas-app/tehas-industry#3185).
- The adapter host serves at most 8 connections at once, shared by all its callers: the console, the dispatcher, a running cycle and its agent, and the MCP server. When a cycle starts during a status poll, the poll's read of the epics or the tickets can be turned away for that one poll and log "the adapter host refused the realm question: the work asked about ended in error". Nothing is lost: the next poll reads again, and the files of the last good read stay in place (tehas-app/tehas-factory#5719).
- On a factory behind an industry whose manager has not written the bot's login (`TEHAS_BOT_LOGIN`, kept as `state/github/login`), `tehas update --pending` mints a token on every run, ends 75 or 78, and does not run the follow-ups it recorded. Writing the bot's login line clears it (tehas-app/tehas-factory#5764).

### Adopter action

From 2.1, v2.1.7 among them. Before the update:

- If `instance.env` sets `PI_RUKAS_FOLLOW=release`, `release:1`, or a line from 1.1 on, set it to `release:1.0`, or take the line out to follow the pin of the release (tehas-app/tehas-factory#5626).
- Take any `GH_TOKEN` line out of `instance.env`, for with it every command stops with 78 (tehas-app/tehas-factory#5568). If you used `gh` on the host, install your own: the update removes `~/tehas/shim`, and `bootstrap.sh user` installs no `gh`. The `gh` an older `bootstrap.sh` put in `~/tehas/bin` stays, at its old pin, for the way back to a version before 2.2, and it comes first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls. Run your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2 (tehas-app/tehas-factory#5181).
- Take `TEHAS_PUSH_PROBE_CMD` out of the settings if it is set: nothing reads it (tehas-app/tehas-factory#5231).
- If `TEHAS_RELEASE_REPO` names a private repository of your own, install the App on it, or make it public: 2.2 reads the releases of such a repository with the app's token only when the app is installed on it, and behind an industry the release repository has to be public (tehas-app/tehas-factory#5622).
- A factory behind an industry needs tehas-industry v2.2.0, which knows the scope of the agent's calls. Upgrade the industry first.
- A host that reaches GitHub through a proxy alone, or that serves a project whose name begins with a dot or ends in `.lock`, cannot take this release: see Known issues.

The update, as the tehas user:

- End your development sessions first, and any `tehas plan` you started by hand: neither the drain nor the update waits for them:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0
  ```

  The first command waits up to an hour. When it still names running cycles, run it again. The update itself is refused while a cycle or a planning turn runs, and says which; a planning turn ends by itself, `tehas status` shows it.
- There is no way back on the same data: the store moves to a new version, which 2.1 refuses to open. The update does not say so on this first step, since the updater that runs is still that of 2.1. It leaves a copy of the store as 2.1 had it, `state/backup/tehas-35-<time>.db`. Keep that copy if you may want to return: `tehas update --to` with your 2.1 version then stops, changes nothing and names the copy, and "Backups and restore" in the manual has the rest, root's step and a new login among it. What was recorded after the copy was made is not in it.
- Root has one step to run after the update, and after `tehas setup` on a new host. Until then no call reaches GitHub and no work starts:

  ```
  sudo git clone https://github.com/tehas-app/tehas-factory /opt/tehas
  sudo git -C /opt/tehas checkout --detach v2.2.0 && sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>
  ```

  If `/opt/tehas` is there already, run `sudo git -C /opt/tehas fetch --tags origin` in place of the first one. Do not leave the checkout out: a copy of an older version takes the files of the adapter host away again. Clone without a token in the address: every account on the host can read it there. Then reboot, or end every session of that user with `sudo loginctl terminate-user <user>` and log in again. Either one ends the cycles that run. On a new host run `tehas setup` once more after that, which starts the dispatcher. `tehas update` prints these lines with the names of your host filled in.
- The update rebuilds the sandbox image once, its base and the layer on top, because the image's files in `host/sandbox` changed since 2.1, and so did the kit of the GitHub plugin, which 2.1 does not have. How long that build takes depends on what Docker still has cached from earlier builds: on the project's build machine such builds took from under a minute to about half an hour. The update waits up to half an hour for the build. If it says that the sandbox step is not done, run `tehas update --pending` before `tehas limit clear`: it runs the build again, and the drain above keeps work from starting until then.
- When the update prints a line that begins with `later:` and names `bootstrap.sh user`, run that command as the tehas user once the update has finished. The way back can print it too.
- Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- On a host with `TEHAS_ADAPTER_UPSTREAM` set, an update from 2.1 that was cut in the middle ends each time with `no token was minted through the upstream`, and a `GH_TOKEN` in the shell does not help. Put the new adapter in place by hand, with the instance's id, the name of its file in `/etc/tehas/instances`, for `ID`, and update again (tehas-app/tehas-factory#5625):

  ```
  cp -R --remove-destination ~/tehas/current/libexec/tehas-adapter ~/tehas/current/libexec/adapter ~/tehas/libexec/
  sudo /usr/bin/systemctl restart tehas-ad-ID.service
  tehas update --to v2.2.0
  ```
- On a factory with an adapter upstream, install.sh and `tehas update` give git the bot's identity when the ids of its accounts are recorded, and stop with exit 78 when git has no identity and the instance has no `TEHAS_BOT_LOGIN` line or no user id is recorded for that login, and name the one that is missing; nothing is installed or updated until it is there (tehas-app/tehas-factory#5720).
- An industry's create already runs `tehas update --pending`. A factory behind an industry whose `state/account-ids` was never written can run `tehas update --pending` once its adapter host answers (tehas-app/tehas-factory#5723).
- Industry v2.2.0-rc.1 and later pin the labels of a factory on create and upgrade. With an earlier industry, or wherever the dispatcher's log says `no label pins in state/labels: run tehas labels`, run `tehas labels` once as the tehas user.

After the update:

- After a way back to 2.1, open the factory's login shells anew: one that was opened under this version still names `tehasbot git-credential`, which the older one does not have.
- If a git config of the tehas user sets `credential.useHttpPath` for `github.com`, take it out: with it the host's git gets no login there (tehas-app/tehas-factory#5181).
- A sandbox image of your own that copied `host/sandbox/gh-shim` into it no longer builds: take that step out, for the `gh` of the plugin's kit takes its place. Such an image needs the helper `tehas-git-credential` (tehas-app/tehas-factory#5181).
- Where plugins are on, `~/.config/tehas` has to be a folder of the tehas user with mode 700, and the App's client id and secret in it plain files with mode 600. The plugin gate refuses anything wider (tehas-app/tehas-factory#5473).
- When a sign-in behind an industry fails, the log of the adapter host names the cause: `sign-in: upstream request unformed` means that the industry is too old, `sign-in: upstream does not serve it` that it holds no sign-in client: set `INDUSTRY_GITHUB_CLIENT_ID` and `INDUSTRY_GITHUB_CLIENT_SECRET` with `industry secrets set`.
- Nothing has to be renamed now. Rename the settings and the files when it suits you, before 2.3.
- A script that calls `tehasbot github-token` or `adapter-token` with `--access` uses `--read`. A script that reads the status of `tehas adapter check` takes 78 as "root's step is still owed": the command of that step is printed above it (tehas-app/tehas-factory#5605). A script that reads the status of `tehasbot adapter-token` meets exit 1 where the Changes above say so (tehas-app/tehas-factory#5638). A program that read `checks.github` of the health report reads `checks.adapter` (tehas-app/tehas-factory#5184).
- If you write a plugin or a site of your own, the plugin port has changed: see `host/docs/contract.md`.
- From any version: an alert on the queue's words must match the new ones. A read of the queue that did not answer, or whose answer could not be read, says `the adapter did not answer` where earlier versions said `GitHub did not answer`, on the status line, `queue     stale: <what> kept from an earlier read, the adapter did not answer`, and in the health line, `The queue snapshot is <age> old: the adapter did not answer the last polls.`, where it said `The queue snapshot is <age> old: GitHub did not answer the last polls.`. A refused read of the queue says `refused` and the port's reason in both, such as `refused: an input is not valid`, and names no error type of GitHub (tehas-app/tehas-factory#5664); from 2.1, an alert on the words v2.1.7 gives a refused read, `GitHub refused the read as` and GitHub's error type, must match these too. The health line's `GitHub failed <n> calls in the last <m> min, the last: ...` became `The adapter failed <n> calls in the last <m> min, the last: ...`, and its `The App's install needs Contents write on the product repository.` became `The install of the adapter's app needs Contents write on the product repository.`; an alert on another message the Changes above list must match its new form too (tehas-app/tehas-factory#5253).

- The messages of the cycle, the dispatcher and the token renewer listed
  here name the adapter or the code host where they named GitHub
  (tehas-app/tehas-factory#5253). An alert on any of these old forms must
  match the new one:
  - `refuse #<issue>: GitHub's answer for it could not be read` became
    `refuse #<issue>: the adapter's answer for it could not be read`.
  - `refuse #<issue>: GitHub could not be asked what the number is (...)`
    became
    `refuse #<issue>: the adapter could not be asked what the number is (...)`.
  - `refuse #<issue>: GitHub's answer for its labels could not be read (...)`
    became
    `refuse #<issue>: the adapter's answer for its labels could not be read (...)`.
  - `refuse #<issue>: GitHub could not be asked for its labels (3 tries, the last: ...)`
    became
    `refuse #<issue>: the adapter could not be asked for its labels (3 tries, the last: ...)`.
  - `tehas work: the issue could not be read for its text: GitHub refused the read, not starting a cycle`
    became
    `tehas work: the issue could not be read for its text: the adapter refused the read, not starting a cycle`,
    and the issue's comment
    `` Tehas started no cycle: the issue could not be read for its text: GitHub refused the read. To retry, apply `tehas:ready`. ``
    became
    `` Tehas started no cycle: the issue could not be read for its text: the adapter refused the read. To retry, apply `tehas:ready`. ``.
    Where the start could not get ready for the read, the old form
    `the issue could not be read for its text: GitHub refused the read`
    became
    `the issue could not be read for its text: the adapter host could not be reached`,
    or `the issue could not be read for its text: no answer within <N>s`
    when the wait ran out, or `the issue could not be read for its text: the adapter refused the read`
    where the adapter refused it, or `the issue could not be read for its text`
    alone for another cause; and where the read itself failed other than
    by a refusal or the wait, such as a site that could not be reached,
    the old form became `the issue could not be read for its text` alone
    (tehas-app/tehas-factory#5665). An alert on the old
    form must match these too.
  - `tehas work: #N is not an open issue, as GitHub answers for it, not starting a cycle`
    became
    `tehas work: #N is not an open issue, as the adapter answers for it, not starting a cycle`,
    and the issue's comment
    `` Tehas started no cycle: #N is not an open issue, as GitHub answers for it. To retry, apply `tehas:ready`. ``
    became
    `` Tehas started no cycle: #N is not an open issue, as the adapter answers for it. To retry, apply `tehas:ready`. ``
  - The report's
    `WARN: the journal will not record the report of #N: its writes go to GitHub with no row`
    became
    `WARN: the journal will not record the report of #N: its writes go to the code host with no row`.
  - The issue's comment
    `Tehas cycle stopped, and its pull request could not be looked up: GitHub did not list the pull requests of the branch ... Look for one there before you retry.`
    became
    `Tehas cycle stopped, and its pull request could not be looked up: the adapter did not list the pull requests of the branch ... Look for one on the code host before you retry.`
  - The issue's comment
    `Tehas cycle handed off with its pull request open and its review unfinished: ... so tehas read its run log for the step it was in and GitHub for the bot's pull request on its branch: ...`
    became
    `Tehas cycle handed off with its pull request open and its review unfinished: ... so tehas read its run log for the step it was in and the adapter for the bot's pull request on its branch: ...`.
  - The dispatcher's `ERROR: GitHub's answer for #N could not be read`
    became `ERROR: the adapter's answer for #N could not be read`.
  - The dispatcher's
    `#N is marked tehas:running: the mark GitHub did not answer was made`
    became
    `#N is marked tehas:running: the mark the adapter did not answer was made`.
  - The token renewer's `tehas: the GitHub token was not renewed, again in Ns`
    became `tehas: the adapter token was not renewed, again in Ns`.

- The messages of the setup, the token, the settings, the record of the
  user ids and the update listed here name the adapter, the adapter's app,
  the code host or github.com where they named GitHub or its App
  (tehas-app/tehas-factory#5253). The Changes above list others. An alert
  on any of these old forms must match the new one:
  - The line that says a plugins run is owed, from `install.sh`, the update,
    the setup and the token:
    `until that run goes, no call of the factory reaches GitHub and the factory starts nothing`
    became
    `until that run goes, no call of the factory reaches the adapter and the factory starts nothing`.
  - The settings: `TEHAS_BOT_LOGIN is not valid: expected the login of a GitHub App, <slug>[bot] (see <file>)`
    became `TEHAS_BOT_LOGIN is not valid: expected the login of the adapter's app, <slug>[bot] (see <file>)`;
    `TEHAS_BOT_LOGIN is not set: the factory acts as its App era login <login> from state/github/login ...`
    became `TEHAS_BOT_LOGIN is not set: the factory acts as the adapter's app login <login> from state/github/login ...`;
    `TEHAS_BOT_LOGIN is not set and state/github/login holds no App login: ...`
    became `TEHAS_BOT_LOGIN is not set and state/github/login holds no login of the adapter's app: ...`;
    and `TEHAS_FIXER_LOGIN is no longer read: the millwright is the GitHub App's login, ...`
    became `TEHAS_FIXER_LOGIN is no longer read: the millwright is the login of the adapter's app, ...`.
  - A line of `state/account-ids` that names no valid login: `the login is not a GitHub login`
    became `the login is not a valid login`.
  - The notice of a release repository or an origin that still names the
    old repository: `which works only while GitHub redirects it`
    became `which works only while github.com redirects it`; and the update's
    `release: there is no release to read from <repo>: the name is wrong, or the repository is private, and GitHub answers the same for both`
    ends `and github.com answers the same for both`.
  - The token: `tehas: the GitHub App's key is not readable at <file>`
    became `tehas: the key of the adapter's app is not readable at <file>`;
    `tehas: the GitHub App's token could not be signed with <file>`
    became `tehas: the token of the adapter's app could not be signed with <file>`;
    `tehas: the GitHub App's login is now <login>, not <old>`
    became `tehas: the login of the adapter's app is now <login>, not <old>`;
    `tehas: GitHub did not answer GET /app for app <id>` and
    `tehas: GitHub's answer for app <id> held no slug`
    became `tehas: the code host did not answer GET /app for app <id>` and
    `tehas: the code host's answer for app <id> held no slug`;
    `tehas: could not find the GitHub App's installation on <repo>: ...`
    became `tehas: could not find the installation of the adapter's app on <repo>: ...`;
    `tehas: the kept token was minted by the App in this process when no adapter host took the call: it reaches every repository the App is installed on, ...`
    became `tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call: it reaches every repository the app is installed on, ...`;
    `tehas: ..., so the App mints the token in this process ...`
    became `tehas: ..., so the adapter's app mints the token in this process ...`;
    `tehas: the App may not write <what> on <repo>: the adapter host mints the host's token only for an App with contents, issues and pull_requests write`
    became `tehas: the adapter's app may not write <what> on <repo>: the adapter host mints the host's token only for an app with contents, issues and pull_requests write`;
    `tehas: GitHub answers the token for <name>, not for <named>`
    became `tehas: the code host answers the token for <name>, not for <named>`;
    `tehas: GitHub's answer for the token of <named> named no repository: ...`,
    `tehas: GitHub's answer for the narrowed mint named no repository: ...`,
    `tehas: GitHub named no repository for the token and would not answer the id of <repo>` and
    `tehas: GitHub's answer for the app's token held no token and expiry`
    say `the code host` where they said `GitHub`;
    `tehas: the App the token is kept for could not be noted in <file>`
    became `tehas: the adapter's app the token is kept for could not be noted in <file>`;
    `tehas: <what> has no route through an upstream: it asks the GitHub App alone, and the App is asked on the direct path only`
    became `tehas: <what> has no route through an upstream: it asks the adapter's app alone, and the adapter's app is asked on the direct path only`,
    and its `the GitHub App mints it alone` became `the adapter's app mints it alone`;
    and `read-only: the App mints the writes, and a read-only host asks it for none`
    became `read-only: the adapter's app mints the writes, and a read-only host asks it for none`.
  - The making of the app by `tehas setup --new-app`:
    `To make the GitHub App <name> for the <account> <owner>, paste this link into your browser's address bar:`
    became `To make the app <name> for the <account> <owner> on GitHub, paste this link into your browser's address bar:`;
    the question `The factory's GitHub App: new to make one, or the ID of one you have`
    became `The adapter's app: new to make one, or the ID of one you have`;
    `--new-app reads GitHub's code on standard input: ...`
    became `--new-app reads the code on standard input: ...`;
    `GitHub did not answer the making of the app from the code (...)`
    became `the adapter did not answer the making of the app from the code (...)`;
    `find it among your GitHub Apps` became `find it among your apps on GitHub`
    in the two lines that say so (the second with `Find`), and `If GitHub's answer carried no client id and secret`
    became `If the adapter's answer carried no client id and secret`;
    `made the GitHub App <slug>: TEHAS_ADAPTER_APP_ID=<id> written to ...`
    became `made the adapter's app <slug>: TEHAS_ADAPTER_APP_ID=<id> written to ...`;
    `GitHub did not say where <slug> is installed (...); ...`
    became `the adapter did not say where <slug> is installed (...); ...`;
    `GitHub's answer for the new app held no ID, name and key; find the app among your GitHub Apps, ...`
    became `the adapter's answer for the new app held no ID, name and key; find the app among your apps on GitHub, ...`;
    `GitHub's answer for the new app held no client id and secret; ...`
    became `the adapter's answer for the new app held no client id and secret; ...`;
    and `the address does not carry the state this run sent to GitHub`
    became `the address does not carry the state this run sent`.
  - The checks of `tehas setup`: `GitHub's answer for the app's token held no token; ...`,
    `GitHub did not say the app's name; ...`,
    `GitHub could not answer the id of <repo> (...); ...` and
    `GitHub's list of the app's repositories does not name <repo>; ...`
    say `the code host` where they said `GitHub`;
    `GitHub did not give the ID of <login> ...` and
    `GitHub's answer held no ID for <login>; ...`
    became `the adapter did not give the ID of <login> ...` and
    `the adapter's answer held no ID for <login>; ...`;
    `no GitHub App: give --new-app to make one, or --app-id <id> --app-key-file <key>`
    became `no adapter's app: give --new-app to make one, or --app-id <id> --app-key-file <key>`;
    `the labelers are GitHub logins separated by spaces, not: ...`
    became `the labelers are logins separated by spaces, not: ...`;
    `the app's owner is a GitHub login, not: <owner>`
    became `the app's owner is a login, not: <owner>`;
    `the App's client id is one word with no space, not: ...`,
    `the App's client secret in <file> is not one word with no space`,
    `the App's client in <file>`,
    `could not write the App's client to <file>: ...` and
    `the App's client id and secret written to <file> and <file>`
    say `the app's client` where they said `the App's client`.
  - `tehas setup` with an upstream named:
    `--app-id, --app-key-file and --new-app are not used with an upstream named: no key is installed and no App is made`
    ends `no app is made`;
    `the release's entry names no host for the child to dial, so the App ask stops: nothing was written`
    says `the app ask stops`;
    `the App <id> configured before stays in instance.env beside the upstream: ...`
    became `the adapter's app <id> configured before stays in instance.env beside the upstream: ...`;
    `no App of the factory's: the run drops the person's gh token, its gh asks the factory's shim and its git the factory's credential helper, on the token minted through the upstream`
    became `no app of the factory's: the run drops the person's gh token, and its git asks the factory's credential helper, on the token minted through the upstream`;
    `no App token check: with an upstream named there is no App of the factory's to mint one`
    became `no app token check: with an upstream named there is no app of the factory's to mint one`.
  - The pin of the project's id, from the setup and the update:
    `GitHub could not be asked for the id of <repo>: ...`,
    `GitHub answers no id for <repo>: the project pin was not recorded`,
    the same two `through the token minted through the upstream`, and
    `no answer for the project id of <repo> yet: GitHub gave none, ...`
    say `the code host` where they said `GitHub`.
  - `tehas update --check`, for a cycle token that cannot push:
    `The cycle token is the GitHub App's, narrowed to <repo> with Contents and Pull requests write and Issues read.`
    became `The cycle token is that of the adapter's app, narrowed to <repo> with Contents and Pull requests write and Issues read.`;
    with an upstream, `The upstream mints it from its own GitHub App, ...`
    became `The upstream mints it from its own app, ...`, and
    `--check asks the App alone` became `--check asks the adapter's app alone`.

From an earlier 2.2.0 release:

- From v2.2.0-rc.2 or v2.2.0-rc.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand, then run `tehas drain --wait 3600`, `tehas update --to v2.2.0`, `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. This release has the code of v2.2.0-rc.2; only its version and its notes differ. No setting, no store step, no alert word and no step of root changes. If the update says that the sandbox step is not done, run `tehas update --pending` before `tehas limit clear`. From v2.2.0-rc.1, see the line above on `tehas update --pending` behind an industry.
- From v2.2.0-beta.6 or an earlier beta: follow the Adopter action of v2.2.0-rc.1 in CHANGELOG.md, leaving out its first line, with `v2.2.0` in place of `v2.2.0-rc.1` in its commands, and then the line above on `tehas update --pending` behind an industry. Its notes hold for this release too.
- From an alpha of 2.2: set the test host up anew with this version. On v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases (see Known issues).

## v2.2.0-rc.2 (2026-12-22)

The second release candidate of the 2.2 line, on the code of v2.2.0-rc.1 with the GitHub plugin v2.0.0, the plugin's release for tehas 2.2, in place of its v2.0.0-rc.2. With it the MCP ticket tools see a pull request's body and the issues it closes, the industry's App can read a blocked marker a person writes on an issue, and the source archive of a commit is read. A list of issues that names no milestone no longer leaves out the issues that have one, and `tehas update --pending` records the account ids a factory behind an industry still owes. The release holds v2.1.7. For test hosts only.

### Changes

New since v2.2.0-rc.1:

- The release brings the GitHub plugin v2.0.0, the plugin's release for tehas 2.2, in place of v2.0.0-rc.2 (tehas-app/tehas-factory#4792). It reads each pull request of the changes delta with its body and the issues that body says it closes, so the MCP ticket tools show a pull request's body and the issues it closes, and a search finds text in it (tehas-app/tehas-plugin-github#333). A marker a person writes in a comment on an issue, such as a blocked marker naming its blockers, is seen by every reader of the ticket's comments (tehas-app/tehas-plugin-github#335). The source archive of a commit is asked in the form GitHub takes, where GitHub refused it before (tehas-app/tehas-plugin-github#336). Its tests replay what GitHub answered for a repository seeded for the factory's port laws (tehas-app/tehas-plugin-github#324). Its own notes have the whole list. A bad version of a plugin is withdrawn by a patch release of tehas that pins a fixed version, as the manual's page on releases says under "Withdrawing a plugin version"; this pin was made that way.
- `tehas update --pending` records the account ids a setup on the adapter upstream's road could not record because the token minting host did not answer yet, with the project pin that setup left owed, and gives git the bot's identity, keeping one git already has. With the ids on record it asks no mint, as before. While no token can be minted through the upstream, the host not answering or refusing, it ends 75, says the ids are still owed and to run it again, and runs no follow-up. It does the same for an allowed labeller added after setup whose id is not recorded yet, and a login whose id cannot be found ends it 78, as `tehas update` does. Without this, such a factory counted no allowed labeller and started no cycle (tehas-app/tehas-factory#5723).
- The adapter host leaves an optional argument with no value out of a GitHub query instead of sending it as `null`. GitHub read a `null` milestone as "issues with no milestone", so a list of issues that named no milestone left out every issue that has one: the cleanup of closed running issues kept `tehas:running` on a closed issue with a milestone, and the status lists and the shipped mark missed such issues (tehas-app/tehas-factory#5729).
- The plugin laws read the recorded answers of the published GitHub plugin: each law takes its standing, its reviewers and its markers from the plugin's book, the replay serves the site's recorded refusals, and the laws that no recording serves are named as not run, each with its ticket. On the plugin v2.0.0 they run green (tehas-app/tehas-factory#5158).

### Known issues

- The record of which calls of the GitHub plugin work against GitHub is made anew from a run with the plugin v2.0.0, which this release pins, in a later release (tehas-app/tehas-factory#5686). Until then the record is that of v2.2.0-beta.2: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand.
- Three calls in the industry's record are served by the plugin v2.0.0 and not yet dated by a run with it: `ticket-writes.wait-on` and `ticket-writes.stop-waiting`, now that the plugin reads a ticket's blocked marker (tehas-app/tehas-plugin-github#335), and `code-host.archive`, now that it asks GitHub for the source archive in the form GitHub takes (tehas-app/tehas-plugin-github#336). A fourth call, `tickets.filed-by`, is made from the workshop chat, which the test run of v2.2.0-rc.1 could not drive, so it left the industry record for that release and stays out of it for this one; it comes back, dated, when a later run serves it.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5666).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image (tehas-app/tehas-factory#5687).
- On a new install, `tehas setup` runs before root's `bootstrap.sh plugins` step, so the host's own token it makes is minted by the adapter's app in this process over every repository the app is installed on. Until that token ends, within the hour, each command it is handed prints a line that begins `tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call`, also after root's step; then the adapter host mints the next one and the line stops (tehas-app/tehas-factory#5658).
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638). The App's key is still read in the program itself and not by the adapter host alone: the checks of `tehas setup` and of the App, the signing of the login, the three pins and the release manifest sign with it there, and so does the mint of a host that has no adapter host (tehas-app/tehas-factory#5658).
- The known issues of the GitHub plugin v2.0.0 hold for this release too, but for the one on a list of issues that names no milestone, which this release cures.
- Where a read of the queue fails in any way but a refusal of its input, such as an answer cut at its bound, a rate limit, or a token that is signed out or may not read, `tehas status` and the health line say that the adapter did not answer, and `checks.queue.staleWhy` is left out. A read that GitHub refuses as not valid is said as refused, with the plugin v2.0.0 (tehas-app/tehas-factory#5664).
- A few messages still say GitHub where the adapter answered or failed to answer, such as the dispatcher's `ERROR: GitHub did not answer for pull request #<pr> of <repo>` (tehas-app/tehas-factory#5671).
- The plugin laws that `scripts/plugin-laws.sh` and the `plugin-laws` workflow run on the packaged GitHub plugin run green on v2.0.0, but not every law runs: the laws that no recording of the plugin's book can serve are listed as not run, each with the plugin's ticket for it (tehas-app/tehas-factory#5158, tehas-app/tehas-plugin-github#339 to tehas-app/tehas-plugin-github#347).
- The shell tests' limit follows the speed of the machine, and nextest ends a test that hangs, but the check that GitHub runs on a change can still end red on a slow runner by time alone, with no test failed (tehas-app/tehas-factory#5580). A release is held to the whole check on a faster machine of the project and to the release gate.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work (tehas-app/tehas-factory#5657).
- Signing in on a plugin's view works only for people who can see the GitHub App, which is private when `tehas setup --new-app` made it: a person outside the account that owns it, an outside collaborator among them, gets GitHub's 404 page, and a sign-in started for a plugin that is not pinned and ready answers an empty 404 (tehas-app/tehas-factory#5708).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear` (tehas-app/tehas-factory#5688).
- In a repository with no CI, the ci step of the cycle's agent may read the empty list of checks as a failure and end the cycle at the ci retry cap, whose handoff says `CI failed 2 times in a row`, though nothing failed. The pull request stays as it is and can be merged by a person, or a reply to the park comment with one of the retries it offers starts the issue again. Seen since v2.2.0-beta.1 (tehas-app/tehas-factory#5698).
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is (tehas-app/tehas-factory#5689).
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session` (tehas-app/tehas-factory#5657).
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive (tehas-app/tehas-plugin-github#331).
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything (tehas-app/tehas-factory#5659).
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- A long run of letters and digits glued after a word that ends in sk-, such as disk- followed by a hash, is hidden as a key would be (tehas-app/tehas-factory#5690).
- `tehas dispatch` or `tehasbot dispatch` typed while another poll holds the dispatcher's lock ends 0 and prints nothing unless the poll that holds the lock has hung for more than half an hour, which it warns of once; the running poll does the work, and `tehas dispatch --dry-run` says that another poll holds the lock (tehas-app/tehas-factory#5709).
- After `tehas limit clear`, `tehas status` can show the old limit until the next timed poll when nothing waits, for the clear asks for no poll then, and the first poll after it still shows the old draining line. `tehas limit --json` shows the limit as it stands (tehas-app/tehas-factory#5735).
- The sandbox build retries its apt step once but not the step that installs the browsers' system packages, so one hash mismatch from an Ubuntu mirror there stops `tehas setup`, and an industry's create of a factory, with `the sandbox build failed (exit 1)`. Run it again (tehas-app/tehas-factory#5730).
- Behind an industry, a factory whose labels were pinned while some granting labels were missing refuses a label the industry makes later, until a person adds its pin to `state/labels` (tehas-app/tehas-factory#5724).
- Behind an industry, a host on which git has only one of `user.name` and `user.email` keeps that half identity when its ids are recorded, and its first cycle stops with `git user.name and user.email are not set`. Set both, or neither (tehas-app/tehas-factory#5725).
- Behind an industry earlier than v2.2.0-rc.1, nothing pins the labels of a factory the industry made, so no `tehas:ready` is credited and no label starts a cycle; the dispatcher says `no label pins in state/labels: run tehas labels` on every poll. Run `tehas labels` once as the tehas user, after the industry has made the labels.
- The adapter host serves at most 8 connections at once, shared by all its callers: the console, the dispatcher, a running cycle and its agent, and the MCP server. When a cycle starts during a status poll, the poll's read of the epics or the tickets can be turned away for that one poll and log "the adapter host refused the realm question: the work asked about ended in error". Nothing is lost: the next poll reads again, and the files of the last good read stay in place (tehas-app/tehas-factory#5719).

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From v2.2.0-rc.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand, then run `tehas drain --wait 3600`, `tehas update --to v2.2.0-rc.2`, `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. No setting, no store step, no alert word and no step of root changes, `bootstrap.sh` is not asked for again, and the sandbox image is not rebuilt: the kit of the GitHub plugin v2.0.0 is that of v2.0.0-rc.2, and nothing else the image is built from changed.
- An industry's create already runs `tehas update --pending`. A factory behind an industry whose `state/account-ids` was never written can run `tehas update --pending` once its adapter host answers.
- From v2.2.0-beta.6 or an earlier version: follow the Adopter action of v2.2.0-rc.1 in this changelog, with `v2.2.0-rc.2` in place of `v2.2.0-rc.1` in its commands. Its notes hold for this release too.

## v2.2.0-rc.1 (2026-12-22)

The first release candidate of the 2.2 line, on the code of v2.2.0-beta.6 with three cures for a factory behind an industry, with the GitHub plugin v2.0.0-rc.2. tehas puts no `gh` on the host: the shim is gone and `bootstrap.sh` installs no `gh`, the ids of the accounts are asked of the adapter program alone, and a `GH_TOKEN` line in `instance.env` stops every command. A factory behind an industry counts every issue it would start as waiting, pins its labels where the industry runs `tehas labels` (industry v2.2.0-rc.1 and later) and gives git its bot's identity, so its first cycle can start. A read of the queue that the site refuses, and a read of the issue that the adapter refuses in `tehas work`, are said as refused, and many messages, help texts and pages that named GitHub name the adapter or the code host; some messages still say GitHub (tehas-app/tehas-factory#5671). The release holds v2.1.7. For test hosts only.

### Changes

New since v2.2.0-beta.5:

- The release brings the GitHub plugin v2.0.0-rc.2, the second release candidate of the plugin (tehas-app/tehas-factory#5685). A GraphQL answer in which GitHub ran nothing and said why, with errors and no data, such as one past GitHub's page limit, is told as GitHub's refusal and no longer as an answer that cannot be read. In the open work, an issue whose own read is refused answers that refusal, where it was told as cut (tehas-app/tehas-plugin-github#323). A blueprint's body that was read and given back with a change is edited, where it was refused as invalid (tehas-app/tehas-plugin-github#325). Its own notes have the whole list.
- The release holds v2.1.7 in the form of 2.2, as the two lines below on a refused read of the queue and on a GraphQL read of more than 100 items a page say; its section is below.
- The laws that run the pinned GitHub plugin component follow the pinned plugin's answers to the newest events and to searches. Their expectations followed the plugin v2.0.0-beta.1, so the laws that the pull-request checks run on the pin were red from the pin of the GitHub plugin v2.0.0-beta.2 (tehas-app/tehas-factory#5641) until this release. The laws now lend the factory's token as core lends it and load the plugin against the shipped plugin entry, its origins included, and several laws that never ran now run. They read the plugin from `TEHAS_PLUGIN_ADAPTER_WASM` and `TEHAS_PLUGIN_ADAPTER_RECORDED`; a run that still sets `TEHAS_PLUGIN_GITHUB_WASM` or `TEHAS_PLUGIN_GITHUB_RECORDED` fails and names the new name. The whole run of `scripts/plugin-laws.sh` is still red; see Known issues. It was a fault of those tests alone; no answer a factory gives was wrong (tehas-app/tehas-factory#5158).
- tehas puts no `gh` on the host. The shim at `~/tehas/shim/gh` is gone, `env.sh` puts no shim on `PATH`, on a read-only instance either, and `bootstrap.sh user` installs no `gh` and `bootstrap.sh check` has no row for it. The update removes `~/tehas/shim`. It leaves the `~/tehas/bin/gh` an older `bootstrap.sh` put there, for a version before 2.2 that `tehas update --to` goes back to runs it. `env.sh` puts `~/tehas/bin` first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls. Run a `gh` of your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2. A `gh` you run on the host acts with your own login; the host's git still acts as the App through `tehasbot git-credential` (tehas-app/tehas-factory#5181)
- `console ids record`, which `install.sh` and `tehas update` run, asks the ids of the accounts only of the adapter program, the release's own or the one in `~/tehas/libexec`, and never of `gh`. Where neither stands it stops with 78, records nothing and names the cure: install the adapter host, which a release install puts in `libexec/tehas-adapter`. So an install from a checkout into a home where no release install put the adapter stops before its first copy (tehas-app/tehas-factory#5522)
- A `GH_TOKEN` line in `instance.env` stops every command with 78, as one in `~/.config/tehas/env` does, and the refusal names the file, so no command acts with it in the App's place (tehas-app/tehas-factory#5568)
- `tehas setup` runs `install.sh` before the product clone while the first install is owed, and no longer because `~/tehas/shim/gh` is missing, and an upstream run no longer needs the shim (tehas-app/tehas-factory#5181)
- The help texts, the dashboard, the front pages, the example instance and the messages of the install scripts name the adapter, the adapter's app and the code host where they named GitHub or its App, and leave the provider out where it adds nothing; the verbs, flags and settings are as they were. Two printed messages changed: `bootstrap.sh plugins` without a repository says `no call of this instance reaches the code host` where it said `reaches GitHub`, and `host/release/get` stops with `could not ask github.com for the newest release of <repo>` where it said `could not ask GitHub` (tehas-app/tehas-factory#5254)
- `tehas update` keeps the token it reads a private release repository with together with the repository it was asked for. When `TEHAS_RELEASE_REPO` names another repository, the update asks a token for that one, rather than lend the kept token of the old one until it ran out (tehas-app/tehas-factory#5647).
- The record of served calls that `TEHAS_LIVE_CALLS` names is never written through a symbolic link: where a link stands at its name, no line is written there and the program says that the record could not be opened (tehas-app/tehas-factory#5648).
- When the site refuses a read of the queue, `tehas status`, the health line and `checks.queue.staleWhy` say it was refused, in the port's words, in place of `the adapter did not answer`. A read that did not answer or spent its budget still says `the adapter did not answer`. This is the part of v2.1.7 that 2.2 takes; GitHub's own error type is not shown (tehas-app/tehas-factory#5664). With the pinned GitHub plugin v2.0.0-rc.2 this holds for a read that GitHub itself refuses in an answer with errors and no data, such as `EXCESSIVE_PAGINATION`, as for one the adapter host refuses before it is sent.
- Console and MCP messages that named GitHub or its App name the adapter, the adapter's app or a login instead, or leave the provider out: `GitHub did not answer for #<n>: <reason>` became `the adapter did not answer for #<n>: <reason>` (`tehas start`); `queue     stale: <what> kept from an earlier read, GitHub did not answer` became `queue     stale: <what> kept from an earlier read, the adapter did not answer` (`tehas status`); `main: GitHub did not say what the default branch is at, left as it is` became `main: the adapter did not say what the default branch is at, left as it is`, `#<n>: no answer from GitHub, kept` became `#<n>: no answer from the adapter, kept` and `GitHub does not show <repo>; nothing was swept by its word` became `the adapter does not show <repo>; nothing was swept by its word` (the preview run and sweep); `--by is not a GitHub login: <login>` became `--by is not a login: <login>` (`tehas answer`); `--login needs a GitHub login` became `--login needs a login`, `not a GitHub login: the word after --login names none` became `not a login: the word after --login names none` and `tehas dev: acts on GitHub as <login>, with the token its caller keeps fresh` became `tehas dev: acts as <login>, with the token its caller keeps fresh` (`tehas dev`); `not a GitHub login: the word given in its place names none` became `not a login: the word given in its place names none` and `the <label> entry names no such kind: a person brings only a user token of an App that expires` became `the <label> entry names no such kind: a person brings only a user token of the adapter's app that expires` (the login token check); the MCP descriptions `The issue on GitHub. Left out without a valid repo.`, `The pull request on GitHub. Left out without a pull request or a valid repo.`, `Its pull request on GitHub. Left out without a pull request or a valid repo.` and `Its link on GitHub.` became `The issue. Left out without a valid repo.`, `The pull request. Left out without a pull request or a valid repo.`, `Its pull request. Left out without a pull request or a valid repo.` and `Its link.` (tehas-app/tehas-factory#5253)
- The messages of the setup, the update, the health line, the token, the record of the user ids, the load of the settings, the store and the plugin gate name the adapter, the adapter's app, the code host or github.com where they named GitHub or its App, and leave the provider out where it adds nothing; the verbs, flags and settings are as they were. The health line's two warnings changed: `The queue snapshot is <age> old: GitHub did not answer the last polls.` became `The queue snapshot is <age> old: the adapter did not answer the last polls.`, and `GitHub failed <n> calls in the last <m> min, the last: ...` became `The adapter failed <n> calls in the last <m> min, the last: ...`; its `The App's install needs Contents write on the product repository.` became `The install of the adapter's app needs Contents write on the product repository.`. The setup and the token: `tehas: the GitHub App is not installed on <repo>; ...` became `tehas: the adapter's app is not installed on <repo>; ...`; `tehas: GitHub did not give the app a token for installation <id> on <repo>; if <repo> was renamed on GitHub, set TEHAS_REPO to its new name` became `tehas: the code host did not give the app a token for installation <id> on <repo>; if <repo> was renamed, set TEHAS_REPO to its new name`; `tehas: another command is making the GitHub token` became `tehas: another command is making the adapter token`; `tehas: GitHub answers the token for <id>, not for <pin> (...)` became `tehas: the token was minted for <id>, not for <pin> (...)`; `could not ask GitHub whether <owner> is an organisation ...` became `could not ask the adapter whether <owner> is an organisation ...`; and the refusal of a setting that is no longer used says `the factory acts as the adapter's app` where it said `the factory acts as a GitHub App`. The record of the user ids: `no GitHub token for the app, so no user id was recorded` became `no adapter token for the app, so no user id was recorded`, `tehas: the login <login> does not resolve to a GitHub account; ...` became `tehas: the login <login> does not resolve to an account; ...`, and `tehas: GitHub could not be asked for the user id of <login>...` became `tehas: the user id of <login> could not be read...`. The line that says a plugins run is owed, from the token, the setup, the update and `install.sh`, says `no call of the factory reaches the adapter` where it said `reaches GitHub`. The plugin gate says `the sign-in needs the client id and secret of the adapter's app` where it said `the sign-in needs the GitHub App's client id and secret`, and the store's `--by` and `--by-id` say `is a login` and `is a user id` where they said `is a GitHub login` and `is a GitHub user id` (tehas-app/tehas-factory#5253)
- A GraphQL read whose page size, its `first` or its `notes`, asks GitHub for more than 100 items a page is refused before it is sent, and the adapter's log line names the limit and the size asked. GitHub refuses such a query whole, which froze the queue on the 2.1 line (tehas-app/tehas-factory#5664).
- `TEHAS_TEXT_WAIT` is no longer spent on what a first call pays once. The connection to the adapter host, the addresses of the names its calls carry and the token are got before the wait begins, within the adapter host's own bounds, so a slow first connection, resolver or token no longer uses up the wait before the read of the issue's text is sent. When the start cannot read the issue, `tehas work` names the cause in three cases: no answer within the wait, an adapter host that could not be reached before the read was sent, and a read the adapter refused. In the other cases, such as a read that could not reach the site or an answer that could not be read, it says only `the issue could not be read for its text`, and the cause is in the line `tehas work: the read of the issue:` that it keeps in `work-<issue>-<stamp>.jsonl.err`, beside the cycle's log. Before, every failure to get ready for the read, and a read that could not reach the site, was said as `GitHub refused the read` (tehas-app/tehas-factory#5665).
- The MCP server gives links to issues and pull requests again. The adapter host made the MCP server's socket so that the login user, who holds the instance's group, could not open it, and the server left the links out of its answers. The socket is now made mode 0666, so the login user and the server's container both reach it; the adapter host still closes a connection of any account but the login user and root. The adapter host makes the socket anew when it starts (tehas-app/tehas-factory#5606).
- The health line of `tehas status` and `tehasbot health` no longer asks for `tehas update` about the sandbox image's instance layer on a host that has no `sandbox.Dockerfile` of its own. It read docker's mark of a missing label as a layer, while the update reads it as none and builds nothing, so the line never went away (tehas-app/tehas-factory#2713)
- The demand a poll counts, `demand.waiting` in `tehas status --json` and `live/demand.json`, holds every issue the poll would start if there were room, read the way the start reads its approval: an issue approved with `tehas start` on the host, by an approval comment where `TEHAS_COMMENT_APPROVAL` is on, or by an allowed account's `tehas:blocked` whose blockers are all closed now counts, as one with an allowed account's `tehas:ready` did. A factory that industry manages gives such an issue a cycle, where it kept the limit at 0 and the issue never started. A `tehas:blocked` whose blocker is still open, a host approval whose title or text changed since, and the bot's own `tehas:ready` with no plan on record where the bot is the millwright, no longer count: the start path does not start them (tehas-app/tehas-factory#5713).
- `tehas setup` pins the granting labels it makes on the adapter's host in `~/tehas/state/labels`, as `tehas labels` does. A fresh setup on that road made the labels and left no pins, so the dispatcher counted no `tehas:ready` and no other granting label until a person ran `tehas labels`. A read of the labels that the adapter refuses now stops the step and says so (tehas-app/tehas-factory#5715).
- With an upstream named, `tehas labels` makes no label: the industry makes them. Industry v2.2.0-rc.1 and later run `tehas labels` on the host on create and upgrade; with an earlier industry, run `tehas labels` once as the tehas user. It names each label missing from the repository and pins, by the same rule, the granting labels it finds. On every road, a read of the labels that fails now fails `tehas labels` and pins nothing, where it went on and could write a file with no pins.
- The pages say who pins the labels: `tehas setup`, `tehas labels`, or the industry through `tehas labels`. The poll never pins; with no pins it says so on every poll, whatever room it has.
- A factory with an adapter upstream gets git's identity for its bot account when the ids of its accounts are recorded, by install.sh and by `tehas update`: the login of the `TEHAS_BOT_LOGIN` line and the id recorded for it. Before, no step set it, and the first work cycle stopped with "git user.name and user.email are not set". An identity that is set already is kept, before anything else is asked. Where git has none, a login or an id that is not there is named and nothing is written (tehas-app/tehas-factory#5720).

### Known issues

- The record of which calls of the GitHub plugin work against GitHub is made from the run of this release candidate, with the plugin v2.0.0-rc.2 it pins, and these notes give its counts once that run is done (tehas-app/tehas-factory#5686). Until then the record is that of v2.2.0-beta.2: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand.
- Three calls in the industry's record are served by no released plugin, so their rows cannot be dated by a run until a plugin serves them: `ticket-writes.wait-on` and `ticket-writes.stop-waiting`, for no released plugin lets the industry read a ticket's blocked marker, so the App never writes the "blocked by" link (tehas-app/tehas-plugin-github#335), and `code-host.archive`, for the plugin asks GitHub for the source archive in a form GitHub refuses (tehas-app/tehas-plugin-github#336). Both are fixed on the plugin's main branch and not yet released. A fourth call, `tickets.filed-by`, is made from the workshop chat, which the test run of this candidate could not drive, so it left the industry record for this release; it comes back, dated, when a later run serves it.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5666).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image (tehas-app/tehas-factory#5687).
- On a new install, `tehas setup` runs before root's `bootstrap.sh plugins` step, so the host's own token it makes is minted by the adapter's app in this process over every repository the app is installed on. Until that token ends, within the hour, each command it is handed prints a line that begins `tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call`, also after root's step; then the adapter host mints the next one and the line stops (tehas-app/tehas-factory#5658).
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638). The App's key is still read in the program itself and not by the adapter host alone: the checks of `tehas setup` and of the App, the signing of the login, the three pins and the release manifest sign with it there, and so does the mint of a host that has no adapter host (tehas-app/tehas-factory#5658).
- The known issues of the GitHub plugin v2.0.0-rc.2 hold for this release too.
- With the MCP ticket tools on (`TEHAS_MCP=1`), a pull request shows no body and no issues it closes, and a search does not find text in a pull request's body, because the GitHub plugin v2.0.0-rc.2 reads changes without their bodies (tehas-app/tehas-plugin-github#333).
- Where a read of the queue fails in any way but a refusal of its input, such as an answer cut at its bound, a rate limit, or a token that is signed out or may not read, `tehas status` and the health line say that the adapter did not answer, and `checks.queue.staleWhy` is left out. A read that GitHub refuses as not valid is said as refused, with the plugin v2.0.0-rc.2 (tehas-app/tehas-factory#5664).
- A few messages still say GitHub where the adapter answered or failed to answer, such as the dispatcher's `ERROR: GitHub did not answer for pull request #<pr> of <repo>` (tehas-app/tehas-factory#5671).
- The plugin laws that `scripts/plugin-laws.sh` and the `plugin-laws` workflow run on the packaged GitHub plugin run red: the run on record, on v2.0.0-rc.1, failed 16 of its 33 groups, and v2.0.0-rc.2 does not yet hold the fuller book (tehas-app/tehas-factory#5158). The cause is the plugin's book of recorded answers, which does not hold the requests the laws send; the cure is a fuller book in the plugin (tehas-app/tehas-plugin-github#324).
- The shell tests' limit follows the speed of the machine, and nextest ends a test that hangs, but the check that GitHub runs on a change can still end red on a slow runner by time alone, with no test failed (tehas-app/tehas-factory#5580). A release is held to the whole check on a faster machine of the project and to the release gate.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work (tehas-app/tehas-factory#5657).
- Signing in on a plugin's view works only for people who can see the GitHub App, which is private when `tehas setup --new-app` made it: a person outside the account that owns it, an outside collaborator among them, gets GitHub's 404 page, and a sign-in started for a plugin that is not pinned and ready answers an empty 404 (tehas-app/tehas-factory#5708).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear` (tehas-app/tehas-factory#5688).
- In a repository with no CI, the ci step of the cycle's agent may read the empty list of checks as a failure and end the cycle at the ci retry cap, whose handoff says `CI failed 2 times in a row`, though nothing failed. The pull request stays as it is and can be merged by a person, or a reply to the park comment with one of the retries it offers starts the issue again. Seen since v2.2.0-beta.1 (tehas-app/tehas-factory#5698).
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is (tehas-app/tehas-factory#5689).
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session` (tehas-app/tehas-factory#5657).
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive (tehas-app/tehas-plugin-github#331).
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything (tehas-app/tehas-factory#5659).
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- A long run of letters and digits glued after a word that ends in sk-, such as disk- followed by a hash, is hidden as a key would be (tehas-app/tehas-factory#5690).
- `tehas dispatch` or `tehasbot dispatch` typed while another poll holds the dispatcher's lock ends 0 and prints nothing unless the poll that holds the lock has hung for more than half an hour, which it warns of once; the running poll does the work, and `tehas dispatch --dry-run` says that another poll holds the lock (tehas-app/tehas-factory#5709).
- Behind an industry earlier than v2.2.0-rc.1, nothing pins the labels of a factory the industry made, so no `tehas:ready` is credited and no label starts a cycle; a `tehas start` approval on the host still starts one. The dispatcher says `no label pins in state/labels: run tehas labels` on every poll. Run `tehas labels` once as the tehas user, after the industry has made the labels (tehas-app/tehas-industry#3185).
- The adapter host serves at most 8 connections at once, shared by all its callers: the console, the dispatcher, a running cycle and its agent, and the MCP server. When a cycle starts during a status poll, the poll's read of the epics or the tickets can be turned away for that one poll and log "the adapter host refused the realm question: the work asked about ended in error". Nothing is lost: the next poll reads again, and the files of the last good read stay in place (tehas-app/tehas-factory#5719).

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From any version, before you update: take any `GH_TOKEN` line out of `instance.env`, for with it every command stops with 78 (tehas-app/tehas-factory#5568). If you used `gh` on the host, install your own: the update removes `~/tehas/shim`, and `bootstrap.sh user` installs no `gh`. The `gh` an older `bootstrap.sh` put in `~/tehas/bin` stays, at its old pin, for the way back to a version before 2.2, and it comes first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls. Run your own by its full path, or remove `~/tehas/bin/gh` if you will not go back to a version before 2.2 (tehas-app/tehas-factory#5181).
- From v2.2.0-beta.6, as the tehas user: this release has the code of v2.2.0-beta.6 and the three cures for a factory behind an industry named in Changes. On such a factory the update gives git the bot's identity; industry v2.2.0-rc.1 and later pin the labels on the upgrade; with an earlier industry, run `tehas labels` once as the tehas user. End your development sessions first, and any `tehas plan` you started by hand, then run `tehas drain --wait 3600`, `tehas update --to v2.2.0-rc.1`, `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. No setting, no store step, no alert word and no step of root changes, but see below for when install.sh and `tehas update` stop with 78 on a factory with an adapter upstream, `bootstrap.sh` is not asked for again, and the sandbox image is not rebuilt.
- From v2.2.0-beta.5, v2.2.0-beta.4 or v2.2.0-beta.3, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-rc.1
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. Since v2.2.0-beta.3 no setting and no store step changes, and root has no new step; the alerts below change. The `bootstrap.sh` of this release installs no `gh`, and `host/versions.env` has no `GH_VERSION` or `GH_SHA256`; root need not run it again for this release. The update leaves the `~/tehas/bin/gh` that an older `bootstrap.sh user` put there. install.sh's `later:` line asks for `bootstrap.sh user` because `versions.env` changed; it has no tool to install for this release, so it can wait.

  The update from these versions does not rebuild the sandbox image. Nothing the image is built from changed: its files in `host/sandbox`, the lines of `host/versions.env` it reads and the kit of the GitHub plugin are those of v2.2.0-beta.3. The `gh` pins that left `host/versions.env` are not counted as the image's, for the image never used them. The same holds from v2.2.0-beta.2. From v2.2.0-beta.1 or from 2.1 the update rebuilds the image once, its base and the layer on top, because the image's files in `host/sandbox` changed since then, and so did the kit of the GitHub plugin, which 2.1 does not have. How long that build takes depends on what Docker still has cached from earlier builds: on the project's build machine such builds took from under a minute to about half an hour. The update waits up to half an hour for the build. If it says that the sandbox step is not done, run `tehas update --pending` before `tehas limit clear`: it runs the build again, and the drain above keeps work from starting until then.
- From v2.2.0-beta.4 or v2.2.0-beta.3: a script that reads the status of `tehasbot adapter-token` meets exit 1 in the two places the Adopter action of v2.2.0-beta.5 names (tehas-app/tehas-factory#5638).
- From v2.2.0-beta.2, from v2.2.0-beta.1 or from 2.1, v2.1.7 among them, follow the Adopter action of v2.2.0-beta.3 in this changelog, with `v2.2.0-rc.1` in place of `v2.2.0-beta.3` in its commands. Its notes hold for this release too, and so does the note of v2.2.0-beta.5 on the exit 1 of `tehasbot adapter-token`. v2.1.7 asks nothing of its own to carry over.
- From any version: an alert on the queue's words must match the new ones. A read of the queue that did not answer, or whose answer could not be read, says `the adapter did not answer` where earlier versions said `GitHub did not answer`, on the status line, `queue     stale: <what> kept from an earlier read, the adapter did not answer`, and in the health line, `The queue snapshot is <age> old: the adapter did not answer the last polls.`, where it said `The queue snapshot is <age> old: GitHub did not answer the last polls.`. A refused read of the queue says `refused` and the port's reason in both, such as `refused: an input is not valid`, and names no error type of GitHub (tehas-app/tehas-factory#5664); from 2.1, an alert on the words v2.1.7 gives a refused read, `GitHub refused the read as` and GitHub's error type, must match these too. The health line's `GitHub failed <n> calls in the last <m> min, the last: ...` became `The adapter failed <n> calls in the last <m> min, the last: ...`, and its `The App's install needs Contents write on the product repository.` became `The install of the adapter's app needs Contents write on the product repository.`; an alert on another message the Changes above list must match its new form too (tehas-app/tehas-factory#5253).

- The messages of the cycle, the dispatcher and the token renewer listed
  here name the adapter or the code host where they named GitHub
  (tehas-app/tehas-factory#5253). An alert on any of these old forms must
  match the new one:
  - `refuse #<issue>: GitHub's answer for it could not be read` became
    `refuse #<issue>: the adapter's answer for it could not be read`.
  - `refuse #<issue>: GitHub could not be asked what the number is (...)`
    became
    `refuse #<issue>: the adapter could not be asked what the number is (...)`.
  - `refuse #<issue>: GitHub's answer for its labels could not be read (...)`
    became
    `refuse #<issue>: the adapter's answer for its labels could not be read (...)`.
  - `refuse #<issue>: GitHub could not be asked for its labels (3 tries, the last: ...)`
    became
    `refuse #<issue>: the adapter could not be asked for its labels (3 tries, the last: ...)`.
  - `tehas work: the issue could not be read for its text: GitHub refused the read, not starting a cycle`
    became
    `tehas work: the issue could not be read for its text: the adapter refused the read, not starting a cycle`,
    and the issue's comment
    `` Tehas started no cycle: the issue could not be read for its text: GitHub refused the read. To retry, apply `tehas:ready`. ``
    became
    `` Tehas started no cycle: the issue could not be read for its text: the adapter refused the read. To retry, apply `tehas:ready`. ``.
    Where the start could not get ready for the read, the old form
    `the issue could not be read for its text: GitHub refused the read`
    became
    `the issue could not be read for its text: the adapter host could not be reached`,
    or `the issue could not be read for its text: no answer within <N>s`
    when the wait ran out, or `the issue could not be read for its text: the adapter refused the read`
    where the adapter refused it, or `the issue could not be read for its text`
    alone for another cause; and where the read itself failed other than
    by a refusal or the wait, such as a site that could not be reached,
    the old form became `the issue could not be read for its text` alone
    (tehas-app/tehas-factory#5665). An alert on the old
    form must match these too.
  - `tehas work: #N is not an open issue, as GitHub answers for it, not starting a cycle`
    became
    `tehas work: #N is not an open issue, as the adapter answers for it, not starting a cycle`,
    and the issue's comment
    `` Tehas started no cycle: #N is not an open issue, as GitHub answers for it. To retry, apply `tehas:ready`. ``
    became
    `` Tehas started no cycle: #N is not an open issue, as the adapter answers for it. To retry, apply `tehas:ready`. ``
  - The report's
    `WARN: the journal will not record the report of #N: its writes go to GitHub with no row`
    became
    `WARN: the journal will not record the report of #N: its writes go to the code host with no row`.
  - The issue's comment
    `Tehas cycle stopped, and its pull request could not be looked up: GitHub did not list the pull requests of the branch ... Look for one there before you retry.`
    became
    `Tehas cycle stopped, and its pull request could not be looked up: the adapter did not list the pull requests of the branch ... Look for one on the code host before you retry.`
  - The issue's comment
    `Tehas cycle handed off with its pull request open and its review unfinished: ... so tehas read its run log for the step it was in and GitHub for the bot's pull request on its branch: ...`
    became
    `Tehas cycle handed off with its pull request open and its review unfinished: ... so tehas read its run log for the step it was in and the adapter for the bot's pull request on its branch: ...`.
  - The dispatcher's `ERROR: GitHub's answer for #N could not be read`
    became `ERROR: the adapter's answer for #N could not be read`.
  - The dispatcher's
    `#N is marked tehas:running: the mark GitHub did not answer was made`
    became
    `#N is marked tehas:running: the mark the adapter did not answer was made`.
  - The token renewer's `tehas: the GitHub token was not renewed, again in Ns`
    became `tehas: the adapter token was not renewed, again in Ns`.

- The messages of the setup, the token, the settings, the record of the
  user ids and the update listed here name the adapter, the adapter's app,
  the code host or github.com where they named GitHub or its App
  (tehas-app/tehas-factory#5253). The Changes above list others. An alert
  on any of these old forms must match the new one:
  - The line that says a plugins run is owed, from `install.sh`, the update,
    the setup and the token:
    `until that run goes, no call of the factory reaches GitHub and the factory starts nothing`
    became
    `until that run goes, no call of the factory reaches the adapter and the factory starts nothing`.
  - The settings: `TEHAS_BOT_LOGIN is not valid: expected the login of a GitHub App, <slug>[bot] (see <file>)`
    became `TEHAS_BOT_LOGIN is not valid: expected the login of the adapter's app, <slug>[bot] (see <file>)`;
    `TEHAS_BOT_LOGIN is not set: the factory acts as its App era login <login> from state/github/login ...`
    became `TEHAS_BOT_LOGIN is not set: the factory acts as the adapter's app login <login> from state/github/login ...`;
    `TEHAS_BOT_LOGIN is not set and state/github/login holds no App login: ...`
    became `TEHAS_BOT_LOGIN is not set and state/github/login holds no login of the adapter's app: ...`;
    and `TEHAS_FIXER_LOGIN is no longer read: the millwright is the GitHub App's login, ...`
    became `TEHAS_FIXER_LOGIN is no longer read: the millwright is the login of the adapter's app, ...`.
  - A line of `state/account-ids` that names no valid login: `the login is not a GitHub login`
    became `the login is not a valid login`.
  - The notice of a release repository or an origin that still names the
    old repository: `which works only while GitHub redirects it`
    became `which works only while github.com redirects it`; and the update's
    `release: there is no release to read from <repo>: the name is wrong, or the repository is private, and GitHub answers the same for both`
    ends `and github.com answers the same for both`.
  - The token: `tehas: the GitHub App's key is not readable at <file>`
    became `tehas: the key of the adapter's app is not readable at <file>`;
    `tehas: the GitHub App's token could not be signed with <file>`
    became `tehas: the token of the adapter's app could not be signed with <file>`;
    `tehas: the GitHub App's login is now <login>, not <old>`
    became `tehas: the login of the adapter's app is now <login>, not <old>`;
    `tehas: GitHub did not answer GET /app for app <id>` and
    `tehas: GitHub's answer for app <id> held no slug`
    became `tehas: the code host did not answer GET /app for app <id>` and
    `tehas: the code host's answer for app <id> held no slug`;
    `tehas: could not find the GitHub App's installation on <repo>: ...`
    became `tehas: could not find the installation of the adapter's app on <repo>: ...`;
    `tehas: the kept token was minted by the App in this process when no adapter host took the call: it reaches every repository the App is installed on, ...`
    became `tehas: the kept token was minted by the adapter's app in this process when no adapter host took the call: it reaches every repository the app is installed on, ...`;
    `tehas: ..., so the App mints the token in this process ...`
    became `tehas: ..., so the adapter's app mints the token in this process ...`;
    `tehas: the App may not write <what> on <repo>: the adapter host mints the host's token only for an App with contents, issues and pull_requests write`
    became `tehas: the adapter's app may not write <what> on <repo>: the adapter host mints the host's token only for an app with contents, issues and pull_requests write`;
    `tehas: GitHub answers the token for <name>, not for <named>`
    became `tehas: the code host answers the token for <name>, not for <named>`;
    `tehas: GitHub's answer for the token of <named> named no repository: ...`,
    `tehas: GitHub's answer for the narrowed mint named no repository: ...`,
    `tehas: GitHub named no repository for the token and would not answer the id of <repo>` and
    `tehas: GitHub's answer for the app's token held no token and expiry`
    say `the code host` where they said `GitHub`;
    `tehas: the App the token is kept for could not be noted in <file>`
    became `tehas: the adapter's app the token is kept for could not be noted in <file>`;
    `tehas: <what> has no route through an upstream: it asks the GitHub App alone, and the App is asked on the direct path only`
    became `tehas: <what> has no route through an upstream: it asks the adapter's app alone, and the adapter's app is asked on the direct path only`,
    and its `the GitHub App mints it alone` became `the adapter's app mints it alone`;
    and `read-only: the App mints the writes, and a read-only host asks it for none`
    became `read-only: the adapter's app mints the writes, and a read-only host asks it for none`.
  - The making of the app by `tehas setup --new-app`:
    `To make the GitHub App <name> for the <account> <owner>, paste this link into your browser's address bar:`
    became `To make the app <name> for the <account> <owner> on GitHub, paste this link into your browser's address bar:`;
    the question `The factory's GitHub App: new to make one, or the ID of one you have`
    became `The adapter's app: new to make one, or the ID of one you have`;
    `--new-app reads GitHub's code on standard input: ...`
    became `--new-app reads the code on standard input: ...`;
    `GitHub did not answer the making of the app from the code (...)`
    became `the adapter did not answer the making of the app from the code (...)`;
    `find it among your GitHub Apps` became `find it among your apps on GitHub`
    in the two lines that say so (the second with `Find`), and `If GitHub's answer carried no client id and secret`
    became `If the adapter's answer carried no client id and secret`;
    `made the GitHub App <slug>: TEHAS_ADAPTER_APP_ID=<id> written to ...`
    became `made the adapter's app <slug>: TEHAS_ADAPTER_APP_ID=<id> written to ...`;
    `GitHub did not say where <slug> is installed (...); ...`
    became `the adapter did not say where <slug> is installed (...); ...`;
    `GitHub's answer for the new app held no ID, name and key; find the app among your GitHub Apps, ...`
    became `the adapter's answer for the new app held no ID, name and key; find the app among your apps on GitHub, ...`;
    `GitHub's answer for the new app held no client id and secret; ...`
    became `the adapter's answer for the new app held no client id and secret; ...`;
    and `the address does not carry the state this run sent to GitHub`
    became `the address does not carry the state this run sent`.
  - The checks of `tehas setup`: `GitHub's answer for the app's token held no token; ...`,
    `GitHub did not say the app's name; ...`,
    `GitHub could not answer the id of <repo> (...); ...` and
    `GitHub's list of the app's repositories does not name <repo>; ...`
    say `the code host` where they said `GitHub`;
    `GitHub did not give the ID of <login> ...` and
    `GitHub's answer held no ID for <login>; ...`
    became `the adapter did not give the ID of <login> ...` and
    `the adapter's answer held no ID for <login>; ...`;
    `no GitHub App: give --new-app to make one, or --app-id <id> --app-key-file <key>`
    became `no adapter's app: give --new-app to make one, or --app-id <id> --app-key-file <key>`;
    `the labelers are GitHub logins separated by spaces, not: ...`
    became `the labelers are logins separated by spaces, not: ...`;
    `the app's owner is a GitHub login, not: <owner>`
    became `the app's owner is a login, not: <owner>`;
    `the App's client id is one word with no space, not: ...`,
    `the App's client secret in <file> is not one word with no space`,
    `the App's client in <file>`,
    `could not write the App's client to <file>: ...` and
    `the App's client id and secret written to <file> and <file>`
    say `the app's client` where they said `the App's client`.
  - `tehas setup` with an upstream named:
    `--app-id, --app-key-file and --new-app are not used with an upstream named: no key is installed and no App is made`
    ends `no app is made`;
    `the release's entry names no host for the child to dial, so the App ask stops: nothing was written`
    says `the app ask stops`;
    `the App <id> configured before stays in instance.env beside the upstream: ...`
    became `the adapter's app <id> configured before stays in instance.env beside the upstream: ...`;
    `no App of the factory's: the run drops the person's gh token, its gh asks the factory's shim and its git the factory's credential helper, on the token minted through the upstream`
    became `no app of the factory's: the run drops the person's gh token, and its git asks the factory's credential helper, on the token minted through the upstream`;
    `no App token check: with an upstream named there is no App of the factory's to mint one`
    became `no app token check: with an upstream named there is no app of the factory's to mint one`.
  - The pin of the project's id, from the setup and the update:
    `GitHub could not be asked for the id of <repo>: ...`,
    `GitHub answers no id for <repo>: the project pin was not recorded`,
    the same two `through the token minted through the upstream`, and
    `no answer for the project id of <repo> yet: GitHub gave none, ...`
    say `the code host` where they said `GitHub`.
  - `tehas update --check`, for a cycle token that cannot push:
    `The cycle token is the GitHub App's, narrowed to <repo> with Contents and Pull requests write and Issues read.`
    became `The cycle token is that of the adapter's app, narrowed to <repo> with Contents and Pull requests write and Issues read.`;
    with an upstream, `The upstream mints it from its own GitHub App, ...`
    became `The upstream mints it from its own app, ...`, and
    `--check asks the App alone` became `--check asks the adapter's app alone`.
- From any version: if the dispatcher's log says `no label pins in state/labels: run tehas labels`, run `tehas labels` as the tehas user.
- From any version: on a factory with an adapter upstream that was set up before this release, run `tehas update` once to give git the bot's identity. On a factory with an adapter upstream, install.sh and `tehas update` now stop with exit 78 when git has no identity and the instance has no `TEHAS_BOT_LOGIN` line or no user id is recorded for that login, and name the one that is missing; nothing is installed or updated until it is there.

## v2.2.0-beta.5 (2026-12-21)

The fifth beta of the 2.2 line, with the GitHub plugin v2.0.0-rc.1. Behind an industry the token of a cycle, a planning turn and a session is asked of the adapter host, as without an industry, and `tehasbot adapter-token` drops a token for another repository, or for an id other than the one on record, with exit 1. The relay refuses a second open of an issue's title while the end of the first is not known, and a plugin is never given answer headers such as `set-cookie`, `www-authenticate` or `location`. For test hosts only.

### Changes

New since v2.2.0-beta.4:

- The release brings the GitHub plugin v2.0.0-rc.1, the first release candidate of the plugin. Its code is that of v2.0.0-beta.3; only its version changes.
- The plugin laws of the adapter host run on a packaged GitHub plugin with `scripts/plugin-laws.sh` and the `plugin-laws` workflow, and such a run fails when the component or the recordings are missing or a law skips (tehas-app/tehas-factory#5158).
- Behind an industry, the token of a cycle, a planning turn and a session, and the host's own token that the shim gives `gh` and git, are asked of the adapter host's credential port, as without an industry. Its answer names the project and the project's id that the industry gave, and `tehasbot adapter-token` drops a token for another repository, or for an id other than the one on record, with exit 1, and keeps nothing. Before, such a token was kept and used. Where the state store cannot answer the id on record, the token is dropped too, with exit 1 and the store's own line, and the next ask is not held off for a minute (tehas-app/tehas-factory#5638)
- Without an industry, where no adapter host takes the call, the line that says the App mints the token in this process says for what: over every repository the App is installed on for the host's own token, and for the one repository asked for every other token. While a host token minted that way is kept, each command that is handed it says so on standard error, until a new token replaces it (tehas-app/tehas-factory#5638)
- Without an industry, a cycle's socket that stands but does not take the call, such as one the user may not open, ends `tehasbot adapter-token` with exit 1 and the socket's own words, and the App does not mint the token in this process then. Before, the App minted it in this process as where no adapter host is (tehas-app/tehas-factory#5638)
- After a failed mint of the host's own token, the adapter host is asked which write the App lacks only where it refused the mint or could not read its answer. A time out or a GitHub that could not be reached ends with its own line, and is no longer followed by a second question to the adapter host (tehas-app/tehas-factory#5638)
- A plugin is never given these answer headers, whatever its vetted entry
  names: `set-cookie`, `set-cookie2`, `www-authenticate`,
  `proxy-authenticate`, `authentication-info`, `proxy-authentication-info`,
  `location`, `content-location`, `refresh` and any `tehas-` header
  (tehas-app/tehas-factory#5639).
- The relay refuses a second `gh issue create` of a title while an earlier create of it may have opened the issue and its end is not known; it lets it through once that create is found or known not made (tehas-app/tehas-factory#5640).
- A record of served calls that `TEHAS_LIVE_CALLS` switches on for a command stays on for what that command runs: the settings load keeps the word. So `tehas setup` hands it to the `install.sh` it runs, and the `console ids record` of that install writes its served calls to the record too. Before, the load swept the word and these ran with the record off.
- With `TEHAS_LIVE_CALLS` set, the record of served calls has a line for the naming of the instance at mount (`site`, `configure-instance`, caller `mount`), so the live run can date the `site.configure-instance` row. A mount whose setting names no repository, or a component built before the naming, writes no line.

### Known issues

- The record of which calls of the GitHub plugin were seen to work against GitHub is that of v2.2.0-beta.2: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand. The record is made anew from the run of the first release candidate.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5181).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - An install from a checkout of the source, where no adapter program stands yet, asks for the user ids of the accounts through `gh`. An install from a release does not (tehas-app/tehas-factory#5522).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image.
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638). The App's key is still read in the program itself and not by the adapter host alone: the checks of `tehas setup` and of the App, the signing of the login, the three pins and the release manifest sign with it there, and so does the mint of a host that has no adapter host (tehas-app/tehas-factory#5658).
- The known issues of the GitHub plugin v2.0.0-rc.1 hold for this release too. On the pause GitHub asks, this release passes the plugin the answer's date, as v2.2.0-beta.3 and later do, so the pause is read as a limit.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work.
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear`.
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is.
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session`.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive.
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything.
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- A long run of letters and digits glued after a word that ends in sk-, such as disk- followed by a hash, is hidden as a key would be.

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From v2.2.0-beta.4 or v2.2.0-beta.3, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.5
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. Nothing new is asked since v2.2.0-beta.3: no setting and no store step changes, and root has no new step: `bootstrap.sh` is that of v2.2.0-beta.3 and v2.2.0-beta.4.
- A script that reads the status of `tehasbot adapter-token` meets exit 1 in two places where before the token was kept or minted in this process: behind an industry, for a token of another repository or of an id other than the one on record, and where the state store cannot answer the id on record; and without an industry, for a cycle's socket that stands but does not take the call. The Changes above say both (tehas-app/tehas-factory#5638).
- From v2.2.0-beta.2, from v2.2.0-beta.1 or from 2.1, follow the Adopter action of v2.2.0-beta.3 in this changelog, with `v2.2.0-beta.5` in place of `v2.2.0-beta.3` in its commands. Its notes hold for this release too.

## v2.2.0-beta.4 (2026-12-21)

The fourth beta of the 2.2 line, with the GitHub plugin v2.0.0-beta.3 still. A provider key glued to a word, a number or another token is hidden whole in logs, as in v2.1.6, which this release holds. For test hosts only.

### Changes

New since v2.2.0-beta.3:

- Tokens glued to one another are hidden whole. A provider key (`sk-`, `sk-proj-`) in a log is hidden whole wherever it stands, also glued to a word, a number or another token. Words with `sk-` inside, such as `task-` and `risk-` words, stay whole unless they look like a key (tehas-app/tehas-factory#5090)
- The release holds v2.1.6; its section is below.

### Known issues

- The record of which calls of the GitHub plugin were seen to work against GitHub is that of v2.2.0-beta.2: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand. The record is made anew from the run of the first release candidate.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5181).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - An install from a checkout of the source, where no adapter program stands yet, asks for the user ids of the accounts through `gh`. An install from a release does not (tehas-app/tehas-factory#5522).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image.
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638).
- The known issues of the GitHub plugin v2.0.0-beta.3 hold for this release too, except the one on the pause GitHub asks, which v2.2.0-beta.3 ended.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work.
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear`.
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is.
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session`.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive.
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything.
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew with this version.
- A long run of letters and digits glued after a word that ends in sk-, such as disk- followed by a hash, is hidden as a key would be.

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From v2.2.0-beta.3, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.4
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. Nothing new is asked since v2.2.0-beta.3: no setting and no store step changes, and root has no new step: `bootstrap.sh` is that of v2.2.0-beta.3.
- From v2.2.0-beta.2, from v2.2.0-beta.1 or from 2.1, follow the Adopter action of v2.2.0-beta.3 in this changelog, with `v2.2.0-beta.4` in place of `v2.2.0-beta.3` in its commands. Its notes hold for this release too.

## v2.2.0-beta.3 (2026-12-21)

The third beta of the 2.2 line, with the GitHub plugin v2.0.0-beta.3. A limit of GitHub now ends with the pause it asks, `tehas update` can take its releases from a private repository that the App is installed on, a plan drafted by pi-rukas 1.0 can be made the issue's text or filed, an issue whose pictures pass 10 MB starts its cycle again, and a cycle that ends while the adapter host is down keeps its end. For test hosts only.

### Changes

New since v2.2.0-beta.2:

- The release brings the GitHub plugin v2.0.0-beta.3. It reads the history of an issue and the activity of a pull request past 100 events, page by page, takes titles with accented letters, apostrophes and square or curly brackets in a search, and reads a list that holds one odd entry, such as a check run whose App no longer exists or an installation of the App that belongs to an enterprise. Its own notes have the whole list
- When GitHub limits the factory, the factory says so and knows when the limit ends. Before, it read the answer as a server error. The adapter host passes the plugin the headers of an answer that the plugin's entry names, the `date` among them, so with the GitHub plugin v2.0.0-beta.3 a limit of GitHub now ends with the pause it asks, also where GitHub asks for a pause while calls are left. This ends the plugin's known issue on it
- The new form of GitHub's tokens is hidden whole in logs, as the older form is, and the prefixes the mask knows come from the GitHub plugin's entry in the release (tehas-app/tehas-factory#5090)
- Tokens glued to one another are hidden whole, as in v2.1.5, which is in this release (tehas-app/tehas-factory#5090)
- A token is hidden from 12 characters after `ghp_`, `gho_`, `ghs_`, `ghu_` or `ghr_`, and from 5 after `github_pat_`, whose rest may also hold `-` (tehas-app/tehas-factory#5090)
- The tables the mask makes to find tokens are made one word at a time, so they stay bounded however long the text is. A word longer than 64 KiB that holds a token's prefix is hidden from the end of that prefix to the word's end (tehas-app/tehas-factory#5090)
- `console --mask` reads its input in pieces of about 1 MiB, cut only at a line end that no key block and no secret value runs over, and holds less than 8 MiB of it at once. What stays open past 4 MiB is hidden: a key block to its footer, and a secret value, a line longer than 4 MiB or text not yet cut, to the end of the input. With a secret value of several lines set, a line end is cut only once the text read past it is long enough to tell, which grows with the square of the longest secret value: from a few KiB on, an input of short lines longer than 4 MiB is hidden whole (tehas-app/tehas-factory#5090)
- `tehas update` can now take its releases from a private repository: when `TEHAS_RELEASE_REPO` names a repository of the instance's own and the app is installed on it, the list and the download ride the app's own token, `--to` included. The token goes to GitHub's API host alone, a redirect to the file store does not carry it, and a refused or expired token ends the read with its cause instead of asking again as nobody. A repository the app is not on is still read as nobody, so it has to be public; behind an industry the release repository has to be public. A token that cannot be had for another cause is named on a warning line and the read goes out as nobody once, so a public repository still updates. Where even the read as nobody finds nothing, the update says so, names the cures, and changes nothing (tehas-app/tehas-factory#5622)
- This ends the known issue of v2.2.0-beta.1 that tehas 2.2 could not read releases from a private repository. A host on v2.2.0-beta.1 whose release repository is private takes this release by the installer, from the release's files fetched with `gh release download` into a directory: `sudo sh install --from <dir> --version <tag> <user>`, as "The installer" on the page Releases and polyfills says. The update of v2.2.0-beta.1 still reads the releases without an account, so there it still says `there is no public repository <owner/name>`, exits 1 and installs nothing (tehas-app/tehas-factory#5622)
- Without an industry, `tehasbot adapter-token` asks the adapter host for each new token, for the repository, the use and the project asked; a token that is not for them is dropped and nothing is kept. Where no adapter host takes the call, as on a host updated from 2.1, the App makes the token in this process as before, and a line on standard error says why. Where the adapter host took the call and failed, the command ends with exit 1 and its line. An App without Contents, Issues or Pull requests write is told so by name (tehas-app/tehas-factory#5226)
- The host's own token, the one the dispatcher and the console act with, is minted by the adapter host for `TEHAS_REPO`, with the permissions of the GitHub plugin's `full` row that the installation holds. The mint is refused, and says so, when the installation lacks Contents, Issues or Pull requests write (tehas-app/tehas-factory#5226)
- `tehas setup --new-app` reads the App's own account, and waits for the App's installation, through the adapter host (tehas-app/tehas-factory#5240)
- `tehas setup` owes root's step also when the instance's adapter host unit is missing, not only when one of the five files of the account is, and then starts no dispatcher. `tehas adapter check` names that unit beside its answers, prints the command of root's step for the version the host runs, and ends with 78 where that unit is missing and every answer of GitHub passed; it ended 0 there. Both decide whether an adapter host belongs to the instance as the installer does; where none belongs, neither says anything new (tehas-app/tehas-factory#5605)
- With `TEHAS_WORK_IMAGES=on`, an issue whose pictures pass the limit of 10 MB starts its cycle again: the picture that does not fit is left out and named with its reason, as in 2.1. A text file or an archive over its limit is left out in the same way, and the page of an item's files says that a file is over the limit, where it said that the file is tried again
- An answer of the adapter host that is longer than one frame of its socket (1 MiB) is told as cut. It broke the connection before, and the command said that the work asked about ended in error. A comment edited many times with long texts now holds its own issue alone
- A cycle that ends while the adapter host is down, for example at a shutdown of the computer, or whose calls to GitHub cannot be prepared in time, keeps its true end: status, step, exit and park go on record instead of `lost`. The next poll tells the issue that end and asks the question of the park, where it gave a general comment and no question
- A plan drafted by pi-rukas 1.0 or later can be made the issue's text, or filed as a new issue: tehas takes the planner's own form out (the lines `Descriptor:` and `Type:`, and the `Prior context inventory`) before it checks and shows the plan, and the rest of the plan stays. In a `tehas:plan` session a plan with no open points starts its cycle without an answer, as the manual says
- A `tehas:refine` session whose drafted plan has no `Later parts` section offers one answer more, **File as a new issue and close this one**, as `4`: replies `1`, `2` and `3` mean what they meant before. The millwright is refused this answer, as it is refused the end. When GitHub took the filing but its answer was lost, the next turn of the session finds the filed plan by its title and closes the original once, or says that nothing was filed and offers the answers again. When a filing leaves the original open, its `Replaced by` comment says why in one sentence
- A reply in a planning session that links no file gets no comment any more. The bot answered it with `Tehas left out of your reply: The text links no file of GitHub's storage.`; it now writes only when a link was left out
- A running refresh on a pull request with a long history no longer ends the poll: its `tehas:refreshing` stays, the log says so once a poll, and the poll goes on
- In a repository with more than 1000 pull requests a retry with all its comments starts, and in one with more than 1000 open issues `tehas status` lists the work. The status run asks one list for each of the six labels it watches there. In a repository with a long owner and name the state labels come off closed issues too
- **File as a new issue** finds a plan that an earlier try may have filed also when its title has an accented letter or an apostrophe, or is long. A title with no plain word at all is still refused by GitHub's search, and nothing is filed then
- A pull request of another repository that closed one of your issues no longer stops the list of a milestone's issues or of the closed ones
- When a cycle opens an issue through the relay and GitHub does not answer, and the search for its title does not find it or cannot be read, the agent reads that the issue may have been opened and its end is not known, and to look through the open issues for its title before asking again, as it already did for a comment or an edit. An open that GitHub surely refused still says it could not be made
- An issue that the poll cannot read counts toward `TEHAS_MAX_AWAITING` only when the host knows a cycle or a pull request of it. Every unread issue counted, so a few of them could hold back all new cycles
- The poll's log says when it ends a planning session because a person took `tehas:question` off by hand, and names the issue. It says what failed under its read of the open issues when the read itself gave an answer, each kind of failure once a poll
- The draft pull request of a stopped cycle, and its comment on the issue, say that nothing in the draft is vouched for by the cycle's gate: the finish rebased the branch and ran no gate after that. They said that its gate did not pass
- `tehas adapter check`, and every other command that loads the settings, no longer prints a raw shell error about a missing `instance.env` before its own message on a host where setup has not been done yet
- Behind an upstream, a call for a token, for the facts of the App or for a sign-in reads forbidden when the App is not installed on the project or may not do what is asked, as other calls already do, where it read as a site that could not be reached. `tehasbot adapter-token --cycle` says which of the two it is and what to do (tehas-app/tehas-factory#5495)
- A release from 2.2 on that does not carry its whole adapter is not installed without it: `tehas update` stops with 78 before it switches, and `install.sh` before its first copy, and both name the missing part and what to do. An install from a checkout goes on without the adapter as before, and so does the way back to a version before 2.2 (tehas-app/tehas-factory#5088)
- `tehas update --to` a version before 2.2 stops with 78 and changes nothing on a factory whose `instance.env` names an upstream, and names the way back in three steps: one for the industry, one for root on the factory's machine, and the first one again. A factory that stands alone goes back as before (tehas-app/tehas-factory#5088)
- A child host of the plugin, such as the one that serves the release read of `tehasbot status`, `tehas update`, `tehas setup` and `tehas ids`, writes its served calls to the record that `TEHAS_LIVE_CALLS` names, as the adapter host does

### Known issues

- The record of which calls of the GitHub plugin were seen to work against GitHub is that of v2.2.0-beta.2: of the 79 calls a factory makes, 72 were seen to work in a recorded run. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand. The record is made anew from the run of the first release candidate.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5181).
  - `tehas adapter check` and the read of the App's login sign with the App's key in their own process, and so does `tehasbot adapter-token` where no adapter host takes the call (tehas-app/tehas-factory#5226).
  - `tehas setup` checks that the App reaches your repository and makes its token by calls of its own (tehas-app/tehas-factory#5240).
  - An install from a checkout of the source, where no adapter program stands yet, asks for the user ids of the accounts through `gh`. An install from a release does not (tehas-app/tehas-factory#5522).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image.
- Behind an industry the tokens come from the industry's gateway. With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5638).
- The known issues of the GitHub plugin v2.0.0-beta.3 hold for this release too, but the one on the pause GitHub asks, which this release ends.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work.
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- At a shutdown of the computer a cycle that is not done within the few seconds the system gives it does not finish its work. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear`.
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is.
- A planning session does not end by itself when you take `tehas:question` off an issue whose history of label changes cannot be read whole. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session`.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive.
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything.
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew, see below.

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From v2.2.0-beta.2, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.3
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain. Root has no new step: `bootstrap.sh` is that of v2.2.0-beta.2.
- A script that reads the status of `tehas adapter check` takes 78 as "root's step is still owed": the command of that step is printed above it, for the version the host runs (tehas-app/tehas-factory#5605).
- A host on v2.2.0-beta.1 or v2.2.0-beta.2 whose release repository (`TEHAS_RELEASE_REPO`) is private takes this release by the installer, as above: the update of both reads the releases without an account. To update from this release on, install the App on that repository, or make it public (tehas-app/tehas-factory#5622).
- From v2.2.0-beta.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.3
  ```

  Then, for the adapter host to stop after the cycles at a shutdown, bring root's copy of tehas to this version and run root's `plugins` part once for each instance. It restarts the adapter host and needs no new login. Without it the factory works as before, and so does a shutdown:

  ```
  sudo git -C /opt/tehas fetch --tags origin
  sudo git -C /opt/tehas checkout --detach v2.2.0-beta.3 && sudo /opt/tehas/bootstrap.sh plugins <user>
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- If `instance.env` sets `PI_RUKAS_FOLLOW=release`, `release:1`, or a line from 1.1 on, set it to `release:1.0` before the update, or take the line out to follow the pin of the release (tehas-app/tehas-factory#5626).
- From v2.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand: neither the drain nor the update waits for them:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.3
  ```

  The first command waits up to an hour. When it still names running cycles, run it again. The update itself is refused while a cycle or a planning turn runs, and says which; a planning turn ends by itself, `tehas status` shows it.
- There is no way back on the same data when you come from 2.1: the store moves to a new version, which 2.1 refuses to open. The update does not say so on this first step, since the updater that runs is still that of 2.1. It leaves a copy of the store as 2.1 had it, `state/backup/tehas-35-<time>.db`. Keep that copy if you may want to return: `tehas update --to` with your 2.1 version then stops, changes nothing and names the copy, and "Backups and restore" in the manual has the rest, root's step and a new login among it. What was recorded after the copy was made is not in it.
- Coming from 2.1, root has one step to run after the update, and after `tehas setup` on a new host. Until then no call reaches GitHub and no work starts:

  ```
  sudo git clone https://github.com/tehas-app/tehas-factory /opt/tehas
  sudo git -C /opt/tehas checkout --detach v2.2.0-beta.3 && sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>
  ```

  If `/opt/tehas` is there already, run `sudo git -C /opt/tehas fetch --tags origin` in place of the first one. Do not leave the checkout out: a copy of an older version takes the files of the adapter host away again. Clone without a token in the address: every account on the host can read it there. Then reboot, or end every session of that user with `sudo loginctl terminate-user <user>` and log in again. Either one ends the cycles that run. On a new host run `tehas setup` once more after that, which starts the dispatcher. `tehas update` prints these lines with the names of your host filled in.
- When the update prints a line that begins with `later:` and names `bootstrap.sh user`, run that command as the tehas user once the update has finished. The way back can print it too.
- Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- After a way back to 2.1, or to v2.2.0-beta.1, open the factory's login shells anew: one that was opened under this version still names `tehasbot git-credential`, which the older one does not have.
- If a git config of the tehas user sets `credential.useHttpPath` for `github.com`, take it out: with it the host's git gets no login there (tehas-app/tehas-factory#5181).
- A sandbox image of your own that copied `host/sandbox/gh-shim` into it no longer builds: take that step out, for the `gh` of the plugin's kit takes its place. Such an image needs the helper `tehas-git-credential` (tehas-app/tehas-factory#5181).
- On a host with `TEHAS_ADAPTER_UPSTREAM` set, an update from 2.1 that was cut in the middle ends each time with `no token was minted through the upstream`, and a `GH_TOKEN` in the shell does not help. Put the new adapter in place by hand, with the instance's id, the name of its file in `/etc/tehas/instances`, for `ID`, and update again (tehas-app/tehas-factory#5625):

  ```
  cp -R --remove-destination ~/tehas/current/libexec/tehas-adapter ~/tehas/current/libexec/adapter ~/tehas/libexec/
  sudo /usr/bin/systemctl restart tehas-ad-ID.service
  tehas update --to v2.2.0-beta.3
  ```
- From v2.2.0-alpha.13 to alpha.16: the update to this release was not tried. Set the test host up anew with this version.
- A factory behind an industry needs tehas-industry v2.2.0-beta.3 or later, which knows the scope of the agent's calls. Upgrade the industry first.
- When a sign-in behind an industry fails, the log of the adapter host names the cause: `sign-in: upstream request unformed` means that the industry is too old, `sign-in: upstream does not serve it` that it holds no sign-in client: set `INDUSTRY_GITHUB_CLIENT_ID` and `INDUSTRY_GITHUB_CLIENT_SECRET` with `industry secrets set`.
- Where plugins are on, `~/.config/tehas` has to be a folder of the tehas user with mode 700, and the App's client id and secret in it plain files with mode 600. The plugin gate refuses anything wider (tehas-app/tehas-factory#5473).
- Nothing has to be renamed now. Rename the settings and the files when it suits you, before 2.3.
- A script that calls `tehasbot github-token` or `adapter-token` with `--access` uses `--read`.
- If you write a plugin or a site of your own, the plugin port has changed: see `host/docs/contract.md`.

## v2.2.0-beta.2 (2026-12-20)

The second beta of the 2.2 line, with the GitHub plugin v2.0.0-beta.2. An open issue with a long history no longer stops the dispatcher, a read-only instance runs the reads whose names hold the word `mutation`, the adapter host stops after the cycles when the computer shuts down, and the host's own git gets its login from tehas. For test hosts only.

### Changes

New since v2.2.0-beta.1:

- The release brings the GitHub plugin v2.0.0-beta.2. An open issue with a long history of label and title changes no longer stops the dispatcher: its history is read apart, after the queue. An issue whose history is past the limit of that read is left out of the poll, whose log says `skip #<n>: it could not be read this poll`, and nothing of it is started, stopped or written to; the other issues go on. A pull request with more than 100 changed files is read whole (tehas-app/tehas-plugin-github#316)
- On a read-only instance (`TEHAS_READ_ONLY=on`) a `gh api` call that reads a project, a branch, a check or a search runs whatever the name is, when the name stands in the path or is given as a field. A name with the letters `mutation` in it, as in a project called `mutation-lab`, made the read count as a write, and its answer was lost. This holds on the host and in the container of a cycle, whose `gh` comes from the kit of the GitHub plugin
- On a read-only instance a `gh api` call that is held back ends with exit 64 and a line that says why. It ended with exit 0 and no answer. So does a graphql query that is no mutation but has the word in its own text, as in `repository(name: "mutation-lab")`: give the name as a field, `-F name=...`, and the query runs. A graphql query that is no mutation runs with `-X POST` too
- When the computer shuts down, the adapter host stops after the cycles of its user, so a cycle can report its end if it is done within the time the system gives it. It comes with root's step, see the Adopter action
- `bootstrap.sh plugins` no longer ends with `runs with NoNewPrivs 0` while the adapter host is still starting. It looks again for about 5 seconds, and still stops when the value stays 0 or cannot be read
- `tehas update` and `./install.sh` name root's step in a `later:` line when the installed unit of the adapter host is not the one of the version they installed. The update goes on and ends as before
- `install.sh` and `tehas update` say all that a person has to do when the adapter host cannot be restarted: a restart that failed no longer hides that root's step is owed too. Where only some of the account's five files are missing, a plain `./install.sh` names them, as `tehas update` does
- `tehas update` no longer warns that the new version does not know `TEHAS_GITHUB_APP_KEY`, `TEHAS_GITHUB_API` or `TEHAS_GITHUB_WRITES_LOG`. It still reads them
- `tehas setup` no longer asks to install the App on the repository that `TEHAS_RELEASE_REPO` names, unless it is the factory's own. It says that the repository has to be public, since releases are read without an account
- The host's own git gets its token for `github.com` from tehas, through `tehasbot git-credential`, and no longer runs `gh` for it. It answers for that one site alone, whatever the case of its letters, and the token is in no argument and no log. A git config of yours that sets `credential.useHttpPath` leaves git without a login there (tehas-app/tehas-factory#5181)
- The sandbox image has no `gh` of its own: the `gh` in a container is the one in the kit of the GitHub plugin, and the build checks that each program of the kit runs in the image. The folder with the container's token is mounted at `/run/tehas/adapter` alone; `/run/tehas/github` is gone (tehas-app/tehas-factory#5181)
- `tehas update`, the first install and the installer inside a release hold a release's signature to the version and the file it was made for. `tehas update` reads `tehas-factory-<version>-linux-x86_64.tar.gz` of a version from v2.2.0-alpha.8 on and `tehas-<version>-linux-x86_64.tar.gz` of an older one (tehas-app/tehas-factory#5229)
- The installer inside a release takes its files from the folder that `--from` names, under either name, and downloads nothing itself. Without `--from` it stops with 64 and names `host/release/get`, which downloads a release and installs it (tehas-app/tehas-factory#5089)
- The issue of a stopped cycle that waits for a person no longer ends up with neither `tehas:running` nor `needs-human-attention` when GitHub does not answer a label change: `needs-human-attention` goes on before `tehas:running` comes off, and an issue that kept `tehas:running` is parked by the next poll. After `tehas stop` it still can in two cases: the cycle's pull request was closed, or the cycle died with a pull request open. An issue that lost its label before this version does not get it back by itself: add the label by hand, or apply `tehas:ready` to retry
- The log of a cycle says why a label change or a comment failed, for example `timed out before sending`. A cycle's start says that it removed a container of an earlier cycle only when there was one
- A read of many issues through the adapter host has one bound for all its parts, 29 seconds, and keeps the issues it had by then. A write shares the bound with the question before it, so no write goes out after the command stopped waiting for it. A command gives up after 5 seconds on an adapter host that takes no more connections; it waited without an end
- The stop of a cycle whose container runs ends within about 282 seconds also when docker and GitHub hang at once, inside the 300 seconds systemd gives it. The calls to GitHub in the report of a stopped cycle share 80 seconds, and each one after that has 2. A stop during the start of a cycle, or while docker hangs in a pause or a resume of the container, can still take longer
- A cycle stopped on a host with a slow name server keeps the labels and comments of its report: a call asks for the addresses of GitHub once, and once more for a host that gave no answer, where it asked eight times. With `TEHAS_ADAPTER_UPSTREAM` set the same holds for the name of the upstream
- The `poll` line of `tehas status`, and `poll` in `tehas api --json`, count the writes of a poll again, the labels of its tidy among them. They said 0, or left the figure out. A cycle's own writes and the label `tehas:shipped` of the status run are not in it. The record of served calls and the adapter's meter count each download of a file of an issue or of a release
- A program that asks for pull requests by several labels, by a label beside an author, a closed issue or a time, or by a label among given numbers gets its answer, and so does one that asks the board for pull requests by number. A question by one label alone is still refused
- The adapter host holds each caller to the scope it names, on every socket. The socket for the agent's account (`TEHAS_ADAPTER_AGENT_UID`) also serves writes on pull requests: open, edit, label, unlabel, comment and close. It serves no merge, no version bump and no tag, and gives no token. With `TEHAS_ADAPTER_UPSTREAM` set, the calls of the agent's scope are sent to the upstream, with the repository's contents read only
- With `TEHAS_ADAPTER_UPSTREAM` set, the record of the user ids and the pins of `tehas setup` get their token in a process of their own (tehas-app/tehas-factory#5237)
- `console label allowed`, which a cycle asks who approved its issue, no longer needs the `gh` of the home. `TEHAS_TIDY_WAIT` and `TEHAS_GH_RETRY` are no names of tehas any more; nothing used their values, and an instance that still sets one gets the warning for a name tehas does not know (tehas-app/tehas-factory#5246)
- The small helper that a command starts to ask GitHub says so in one line when it cannot remove its own folder at its end, and the command tries once more
- The manual says that without the socket folder of the adapter host the poll stops with 78, says what to do and starts nothing, and how a bad version of the GitHub plugin is withdrawn by a patch release of tehas (tehas-app/tehas-factory#5598)

### Known issues

- Of the 79 calls of the GitHub plugin that a factory makes, 72 were seen to work in a recorded run against GitHub. Seven rest on reading the code alone: `site.configure-instance`, `identity.assignable`, `ticket-writes.prepare`, `tickets.link`, `code-host.cite`, `code-host.link` and `code-host.recent-releases`. Five were served only with a stand-in for the planner or with a section of a plan written by hand. The record is made anew from the run of the first release candidate.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, the one of the GitHub plugin's kit, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5181).
  - A factory that stands alone gets its App's token, and looks up where the App is installed, by calls of `tehasbot adapter-token` itself. Behind an industry the token comes from the industry's gateway (tehas-app/tehas-factory#5226).
  - `tehas setup` waits for the App to be installed and checks that it reaches your repository (tehas-app/tehas-factory#5240).
  - An install from a checkout of the source, where no adapter program stands yet, asks for the user ids of the accounts through `gh`. An install from a release does not (tehas-app/tehas-factory#5522).
  - Git fetches and pushes as before, with its token from `tehasbot git-credential`, and so does the build of the sandbox image.
- An open issue whose history of label and title changes is past the limit of the plugin's read is left out of every poll, as above: no work starts on it, and a cycle of it is not stopped or finished by the poll. Close that issue, and open a new one for its work.
- `tehas setup` sees that root's step is owed by the files of your account, not by the adapter host's unit. When the unit alone is gone, setup says nothing and starts the dispatcher, whose polls then fail; `./install.sh` names the step (tehas-app/tehas-factory#5605).
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- An instance whose own release repository (`TEHAS_RELEASE_REPO`) is private cannot be updated with this release, nor sent back with `--to`: the releases are read without an account. `tehas update` says so and installs nothing. Stay on the version you run, or take the line out of `instance.env` to update from the releases of tehas itself (tehas-app/tehas-factory#5622).
- When the adapter host does not answer as a cycle ends, for example when a cycle is stopped while the computer's name lookups are very slow, or when the computer shuts down and the cycle is not done within the few seconds the system gives it, the cycle's end may not be recorded. The next poll marks the issue `needs-human-attention` and says so in a comment; what the cycle had come to is in its log. Look for a pull request it may have opened, and apply `tehas:ready` to run it again. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear`.
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is.
- A planning session does not end by itself when you take `tehas:question` off an issue with more than 100 label changes. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session`.
- A planning session shows its plan, but with pi-rukas 1.0 tehas cannot make it the text of the issue or file it as a new one, since the plan still carries the planner's own form. Copy the plan by hand. If you make a new issue of it, close the original yourself: tehas leaves it open, and would also do so after filing such a plan itself, with the label `tehas:refined`. It is the same in 2.1.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive.
- With `TEHAS_WORK_IMAGES=on`, an issue whose pictures come to more than 10 MB starts no cycle. 2.1 left out the pictures over the limit and started. Make the pictures smaller, take a link out, or turn the setting off.
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything.
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew, see below.

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- From v2.2.0-beta.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.2
  ```

  Then, for the adapter host to stop after the cycles at a shutdown, bring root's copy of tehas to this version and run root's `plugins` part once for each instance. It restarts the adapter host and needs no new login. Without it the factory works as before, and so does a shutdown:

  ```
  sudo git -C /opt/tehas fetch --tags origin
  sudo git -C /opt/tehas checkout --detach v2.2.0-beta.2 && sudo /opt/tehas/bootstrap.sh plugins <user>
  ```

  Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- If `instance.env` sets `PI_RUKAS_FOLLOW=release`, `release:1`, or a line from 1.1 on, set it to `release:1.0` before the update, or take the line out to follow the pin of the release (tehas-app/tehas-factory#5626).
- From v2.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand: neither the drain nor the update waits for them:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.2
  ```

  The first command waits up to an hour. When it still names running cycles, run it again. The update itself is refused while a cycle or a planning turn runs, and says which; a planning turn ends by itself, `tehas status` shows it.
- There is no way back on the same data when you come from 2.1: the store moves to a new version, which 2.1 refuses to open. The update does not say so on this first step, since the updater that runs is still that of 2.1. It leaves a copy of the store as 2.1 had it, `state/backup/tehas-35-<time>.db`. Keep that copy if you may want to return: `tehas update --to` with your 2.1 version then stops, changes nothing and names the copy, and "Backups and restore" in the manual has the rest, root's step and a new login among it. What was recorded after the copy was made is not in it.
- Coming from 2.1, root has one step to run after the update, and after `tehas setup` on a new host. Until then no call reaches GitHub and no work starts:

  ```
  sudo git clone https://github.com/tehas-app/tehas-factory /opt/tehas
  sudo git -C /opt/tehas checkout --detach v2.2.0-beta.2 && sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>
  ```

  If `/opt/tehas` is there already, run `sudo git -C /opt/tehas fetch --tags origin` in place of the first one. Do not leave the checkout out: a copy of an older version takes the files of the adapter host away again. Clone without a token in the address: every account on the host can read it there. Then reboot, or end every session of that user with `sudo loginctl terminate-user <user>` and log in again. Either one ends the cycles that run. On a new host run `tehas setup` once more after that, which starts the dispatcher. `tehas update` prints these lines with the names of your host filled in.
- When the update prints a line that begins with `later:` and names `bootstrap.sh user`, run that command as the tehas user once the update has finished. The way back can print it too.
- Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- After a way back to 2.1, or to v2.2.0-beta.1, open the factory's login shells anew: one that was opened under this version still names `tehasbot git-credential`, which the older one does not have.
- If a git config of the tehas user sets `credential.useHttpPath` for `github.com`, take it out: with it the host's git gets no login there (tehas-app/tehas-factory#5181).
- A sandbox image of your own that copied `host/sandbox/gh-shim` into it no longer builds: take that step out, for the `gh` of the plugin's kit takes its place. Such an image needs the helper `tehas-git-credential` (tehas-app/tehas-factory#5181).
- On a host with `TEHAS_ADAPTER_UPSTREAM` set, an update from 2.1 that was cut in the middle ends each time with `no token was minted through the upstream`, and a `GH_TOKEN` in the shell does not help. Put the new adapter in place by hand, with the instance's id, the name of its file in `/etc/tehas/instances`, for `ID`, and update again (tehas-app/tehas-factory#5625):

  ```
  cp -R --remove-destination ~/tehas/current/libexec/tehas-adapter ~/tehas/current/libexec/adapter ~/tehas/libexec/
  sudo /usr/bin/systemctl restart tehas-ad-ID.service
  tehas update --to v2.2.0-beta.2
  ```
- From v2.2.0-alpha.13 to alpha.16: the update to this release was not tried. Set the test host up anew with this version.
- A factory behind an industry stays where it is for now. It needs tehas-industry v2.2.0-beta.2, which knows the scope of the agent's calls and comes after this release. Upgrade the industry first, once it is out.
- When a sign-in behind an industry fails, the log of the adapter host names the cause: `sign-in: upstream request unformed` means that the industry is too old, `sign-in: upstream does not serve it` that it holds no sign-in client: set `INDUSTRY_GITHUB_CLIENT_ID` and `INDUSTRY_GITHUB_CLIENT_SECRET` with `industry secrets set`.
- Where plugins are on, `~/.config/tehas` has to be a folder of the tehas user with mode 700, and the App's client id and secret in it plain files with mode 600. The plugin gate refuses anything wider (tehas-app/tehas-factory#5473).
- Nothing has to be renamed now. Rename the settings and the files when it suits you, before 2.3.
- A script that calls `tehasbot github-token` or `adapter-token` with `--access` uses `--read`.
- If you write a plugin or a site of your own, the plugin port has changed: see `host/docs/contract.md`.

## v2.2.0-beta.1 (2026-12-20)

The first beta of the 2.2 line. The factory's programs read and write issues, pull requests and releases through a program of its own on your host, the adapter host, and the GitHub plugin that comes with the release. A few things still ask GitHub directly; the known issues list them. From here on the public interfaces only gain, nothing is taken away or renamed. For test hosts only.

### Changes

For everyone who comes from 2.1:

- The dispatcher, the cycles' supervisor, the status run and the planning turns read and write GitHub through the adapter host, and none of them falls back to `gh`. Where the adapter host does not run, no work starts, and the line says what to set up (tehas-app/tehas-factory#5448, tehas-app/tehas-factory#5224, tehas-app/tehas-factory#5522)
- The release brings the GitHub plugin, v2.0.0-beta.1, and checks it before it installs anything. There is nothing to fetch by hand (tehas-app/tehas-factory#5102, tehas-app/tehas-factory#5531)
- What was called github is called adapter: `tehas github check` is `tehas adapter check`, `tehasbot github-token` is `tehasbot adapter-token`, the settings `TEHAS_GITHUB_*` are `TEHAS_ADAPTER_*`, and the files `github-app.*` are `adapter-app.*`. The old names work until 2.3, with a notice that names the new one (tehas-app/tehas-factory#5183)
- `tehas github writes` is gone. It ends with exit 1 and says why (tehas-app/tehas-factory#5183)
- No container has a GitHub token in its environment any more. Git and `gh` read it from a folder that is mounted read-only (tehas-app/tehas-factory#5203)
- `gh issue create`, `edit` and `comment` in the container of a cycle go to the host, which writes for the agent. What the host cannot carry, a label for example, is refused in one line that names `tehas-ask` (tehas-app/tehas-factory#5569)
- What an account may do on the project is read by the factory itself. The plugin's word can lower the answer and never raise it, so a mistake in a plugin cannot let a stranger start work (tehas-app/tehas-factory#5243)
- An issue is no longer held because one of its comments was edited, or because it has more than 100 comments: the edits are read, and of a long thread the newest 100 comments count. Seen on a real host for an edited comment, in tests alone for a long thread (tehas-app/tehas-factory#5100)
- The files attached to an issue come down through the adapter host. GitHub is asked which files the issue holds, only those are fetched, and the program that hands them to the agent holds no token (tehas-app/tehas-factory#5486, tehas-app/tehas-factory#5578)
- `tehas setup --new-app` makes the App through the adapter host. Its key and secret are kept only as files for your account alone and are never printed. When the making fails, it says whether the code can be used again (tehas-app/tehas-factory#5240)
- `tehas setup` and `tehas init-product` use nothing of your own git settings and no token of your environment (tehas-app/tehas-factory#5560)
- The way back to a 2.1 release names the step that root owes after it, with the commands for your host, when it is refused and again at its end, and the manual has it: root's copy on the older version, its `plugins` part, and a new login. Without it the older version's poll ends with 78 and `the adapter host serves no realm`
- When `instance.env` names the App twice, in `TEHAS_ADAPTER_APP_ID` and `TEHAS_GITHUB_APP_ID`, with two ids that differ, each command says so and which one it uses. v2.1.3 read the old name alone
- A first install from a release that stopped before it installed anything leaves no line in the release history and no files of that version
- When a sandbox could not push, the next start is tried again after ten minutes by itself (tehas-app/tehas-factory#5231)
- Updating an issue from a drafted plan keeps the whole old text in its comment (tehas-app/tehas-factory#5577)
- A failed call is told by its kind: a limit and until when, a refusal, or a site that does not answer. It is never shown as an empty list (tehas-app/tehas-factory#5232, tehas-app/tehas-factory#5585)
- `tehas status` asks once more when GitHub does not answer for a moment, and shows the calls of the last poll as `calls` (tehas-app/tehas-factory#5176, tehas-app/tehas-factory#5251)
- The links in `tehas status`, `tehas history` and the plans come from what GitHub answers. A link that could not be read is left out (tehas-app/tehas-factory#5236)
- The release files have a second name, `tehas-factory-<version>-linux-x86_64.tar.gz`. The name of 2.1 stays beside it through 2.2 (tehas-app/tehas-factory#5399)
- The update from 2.1 is refused while a cycle or a planning turn runs, names the issue that still runs and installs nothing. From this version on, `tehas update` asks the version it goes to, before it switches, whether that version reads this host's store: it says first when there is no way back on the same data, and on the way down it names the copy to go back on (tehas-app/tehas-factory#5088)
- The step that root owes after an update or a setup is printed once, as commands you can type as they stand, from root's own copy in `/opt/tehas`. A copy there that is not root's alone, or that was cloned from elsewhere, is named with what is wrong, and no command is printed for it (tehas-app/tehas-factory#5617)
- Everything of v2.1.1, v2.1.2 and v2.1.3 is in this release, `TEHAS_ADAPTER=off` read as unset among it (tehas-app/tehas-factory#5110). Of v2.1.4 it has wasmtime 51.0.2, which fixes RUSTSEC-2026-0691, RUSTSEC-2026-0692 and RUSTSEC-2026-0693, but not the whole guard of a read-only instance, see the known issues
- The update from 2.1 goes through. It asked the adapter program of 2.1 a question that one does not know, and stopped. One that a full disk or a power cut stopped in the middle is finished by the next `tehas update`, except on a host that names an upstream, see below (tehas-app/tehas-factory#5625)
- A command waits for the adapter host as long as the host may work on its call, about half a minute at most. It gave up after five seconds before, so a slow answer of GitHub ended as a timeout. A stop still ends a start or a poll at once (tehas-app/tehas-factory#5621)
- After a stop, each call of a cycle's report ends at its own bound again, 20 seconds (`TEHAS_CYCLE_STOP_GH_WAIT`), and is tried once (tehas-app/tehas-factory#5621)
- This version takes no pi-rukas from 1.1 on, since it cannot build its sandbox image on one. An instance that sets `PI_RUKAS_FOLLOW=release`, `release:1`, or `release:1.1` or later is refused with 78 and the line to set, by the update before it switches, and by `install.sh`, `tehas setup` and the sandbox build, which now refuse a line before 0.17 as well. A factory that runs is not stopped. `branch:` and `commit:` pass, and one from v1.1.0 on then does not build (tehas-app/tehas-factory#5626)

New since v2.2.0-alpha.16:

- A factory that stands alone runs its cycles to the end. A cycle and a planning turn run from a copy of the programs and did not find their token there, and the supervisor of a cycle could not change a label or comment. With `TEHAS_WORK_IMAGES=on` an issue with a picture starts a cycle again, see the known issues for private repositories. A command that finds no token kept for it says so and names the folder
- An open issue with a sub-issue in another repository no longer stops the dispatcher. The title of that sub-issue is taken out of the answer, its number, state, link and repository stay. The issue itself starts once its sub-issues are closed, as before
- Two commands that each start a small helper of their own to ask GitHub, as `tehas update` and the status run do to read the releases, no longer get in each other's way
- A program that asks the board for the open issues with a given label, as an industry does, gets its answer again
- A read-only instance (`TEHAS_READ_ONLY=on`) writes nothing to GitHub, as in 2.1; it still reads. In the alphas the tidy of a poll, the status run, `tehas labels`, `tehas stop`, setup, a planning turn and the preview still wrote
- The dispatcher reads its queue again, and work starts by itself. Single tickets, their blockers and parts, checks and searches are read too (tehas-app/tehas-factory#5608, tehas-app/tehas-factory#5604)
- A project of any size is read to its end (tehas-app/tehas-plugin-github#300, tehas-app/tehas-plugin-github#301)
- A pull request can be opened with its files (tehas-app/tehas-factory#5609, tehas-app/tehas-plugin-github#304)
- A factory without an industry gets its token, so its dispatcher, its cycles, `tehas labels` and `tehas epics` reach GitHub (tehas-app/tehas-factory#5237, tehas-app/tehas-factory#5244)
- `TEHAS_PLUGIN_ACCESS=read` and `triage` let people into the pages of a plugin again (tehas-app/tehas-factory#5603)
- The MCP server gives links to issues and pull requests again, after the root step below (tehas-app/tehas-factory#5606)
- What is done as a person goes out under that person's own token, and only on the project of the factory (tehas-app/tehas-factory#5591)
- An App that is not installed and an App that is not allowed to do something are told apart when an ordinary call is refused. The calls for a token, for the facts of the App and for the sign-in still say that the site could not be reached (tehas-app/tehas-factory#5495)
- A project with a long owner and name can be served (tehas-app/tehas-factory#5615)
- A secret that is cut in two while a file is passed on is still held back (tehas-app/tehas-factory#5436)
- On a new host `tehas setup` ends with the root step that is owed, and starts no dispatcher before it was run (tehas-app/tehas-factory#5605)
- An install restarts the adapter host and waits up to half a minute for its answer. One that does not answer is a line that begins with `later:`, with the reason, and not a failed install (tehas-app/tehas-factory#5088)
- A program that asks for the newest issues, or for their number, by what blocks them, by their parent or by an issue they mention is told that this cannot be asked. Before, it got more issues than it asked for. No tehas program asks so
- On a busy machine, moving the state of a factory waits up to twenty seconds for the user's services before it refuses (tehas-app/tehas-factory#5580)
- People can sign in to the plugins' views of a factory that stands behind an industry. The industry's gateway holds the App's client secret and trades the code. The adapter host of the industry's settings repository can ask for a token that reads files and nothing more (tehas-app/tehas-factory#5620)

### Known issues

- On a real host, the update from v2.1.4, root's step, the first polls and the way back to v2.1.4 were seen working against GitHub. On a second host, set up new, a product proposal, an issue with a picture taken to a merged pull request, two more cycles to a pull request and a finish were seen too. Of two plans one was filed as a new issue and one became the text of its issue, with a stand-in for the planner's text, since the pi-rukas of this release cannot write one that tehas takes, see below. Not seen on a host: a refresh that resolves a conflict, a preview that is built, and a blocked issue that starts when its blocker closes. The package was put on both hosts by hand, so the download of this release was not part of it.
- These still ask GitHub directly and not through the adapter host:
  - `gh` in the container of a cycle, with the token from the mounted folder: what the agent reads with it, and the pull request at the end of the cycle (tehas-app/tehas-factory#5181).
  - A factory that stands alone gets its App's token, and looks up where the App is installed, by calls of `tehasbot adapter-token` itself. Behind an industry the token comes from the industry's gateway (tehas-app/tehas-factory#5226).
  - `tehas setup` waits for the App to be installed and checks that it reaches your repository (tehas-app/tehas-factory#5240).
  - An install from a checkout of the source, where no adapter program stands yet, asks for the user ids of the accounts through `gh`. An install from a release does not (tehas-app/tehas-factory#5522).
  - Git fetches and pushes as before, and so does the build of the sandbox image.
- `tehas setup` sees that root's step is owed by the files of your account, not by the adapter host's unit. When the unit alone is gone, setup says nothing and starts the dispatcher, whose polls then fail; `./install.sh` names the step (tehas-app/tehas-factory#5605).
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- An instance whose own release repository (`TEHAS_RELEASE_REPO`) is private cannot be updated with this release, nor sent back with `--to`: the releases are read without an account. `tehas update` says so and installs nothing. Stay on the version you run, or take the line out of `instance.env` to update from the releases of tehas itself. It comes back with a later beta (tehas-app/tehas-factory#5622)
- On a read-only instance, a `gh api` read can be taken for a write when the word `mutation` stands in it, in the name of a project or a branch for example. It is not sent. A graphql query then ends with exit 0 and a line on standard error, any other call with exit 64. tehas v2.1.4 has the cure, this line gets it before the first release candidate.
- When the adapter host does not answer as a cycle ends, for example when the computer is shut down while a cycle runs, or when a cycle is stopped while the computer's name lookups are very slow, the cycle's end may not be recorded. The next poll marks the issue `needs-human-attention` and says so in a comment; what the cycle had come to is in its log. Look for a pull request it may have opened, and apply `tehas:ready` to run it again. `tehas drain --wait 3600` before a shutdown avoids it; no work starts after a drain until you run `tehas limit clear`. A later beta makes this rarer; before a shutdown the drain stays the safe way, since the system gives a cycle only a few seconds to end.
- Root's step, `bootstrap.sh plugins`, can end with the words that the adapter host runs with `NoNewPrivs 0` although all is well, because it looks too early. Run the same command once more: it looks again each time. If it ends without an error, go on, and `tehas adapter check` shows whether the host answers. If it says the same a second time, the fence is missing: do what the message says before you go on.
- After root's step `systemctl --failed` lists `tehas-op-<id>.service`, the program for start hooks of plugins. It has no socket yet and ends at once. Nothing else needs it, and you can leave it as it is.
- An open issue with a very long history of label changes stops the dispatcher: each poll ends with `the open work of the queue could not be read: refused: an input is not valid`, and nothing starts. The line does not name the issue. Close that issue, and open a new one for its work, and the next poll goes on. This comes right before the first release candidate. Run this beta on a test repository only.
- A planning session does not end by itself when you take `tehas:question` off an issue with more than 100 label changes. The poll says so and names the issue. Close the issue, or put the label back and reply `End this planning session`.
- A planning session shows its plan, but with pi-rukas 1.0 tehas cannot make it the text of the issue or file it as a new one, since the plan still carries the planner's own form. Copy the plan by hand. If you make a new issue of it, close the original yourself: tehas leaves it open, and would also do so after filing such a plan itself, with the label `tehas:refined`. It is the same in 2.1.
- Pictures and attached files of an issue in a private repository do not arrive. With `TEHAS_WORK_IMAGES=on` such an issue starts no cycle, and the line says why: leave the setting off there. Those of a public repository arrive.
- With `TEHAS_WORK_IMAGES=on`, an issue whose pictures come to more than 10 MB starts no cycle. 2.1 left out the pictures over the limit and started. Make the pictures smaller, take a link out, or turn the setting off. This comes right before the first release candidate.
- A project whose name begins with a dot or ends in `.lock` gets no token (tehas-app/tehas-plugin-github#310). 2.1 could serve such a project, so do not update a host that has one.
- A host that reaches GitHub through a proxy alone cannot take this release. The adapter host speaks to GitHub directly and reads no proxy setting, where 2.1 asked `gh`, which does. The update stops before it changes anything.
- On a host that runs v2.2.0-alpha.13 to alpha.16, `tehas update` cannot list the releases, with `--to` too (tehas-app/tehas-plugin-github#301). Set such a host up anew, see below.

### Adopter action

- Upgrade a test host only. `latest` never points at a pre-release, so name the version.
- If `instance.env` sets `PI_RUKAS_FOLLOW=release`, `release:1`, or a line from 1.1 on, set it to `release:1.0` before the update, or take the line out to follow the pin of the release (tehas-app/tehas-factory#5626).
- From v2.1, as the tehas user. End your development sessions first, and any `tehas plan` you started by hand: neither the drain nor the update waits for them:

  ```
  tehas drain --wait 3600
  tehas update --to v2.2.0-beta.1
  ```

  The update may warn that this version does not know `TEHAS_GITHUB_APP_KEY`. That is not so: the old name is read until 2.3. Leave the line in, or rename it to `TEHAS_ADAPTER_APP_KEY` after the update.

  The first command waits up to an hour. When it still names running cycles, run it again. The update itself is refused while a cycle or a planning turn runs, and says which; a planning turn ends by itself, `tehas status` shows it.
- There is no way back on the same data when you come from 2.1: the store moves to a new version, which 2.1 refuses to open. The update does not say so on this first step, since the updater that runs is still that of 2.1. It leaves a copy of the store as 2.1 had it, `state/backup/tehas-35-<time>.db`. Keep that copy if you may want to return: `tehas update --to` with your 2.1 version then stops, changes nothing and names the copy, and "Backups and restore" in the manual has the rest, root's step and a new login among it. What was recorded after the copy was made is not in it.
- Root has one step to run after the update, and after `tehas setup` on a new host. Until then no call reaches GitHub and no work starts:

  ```
  sudo git clone https://github.com/tehas-app/tehas-factory /opt/tehas
  sudo git -C /opt/tehas checkout --detach v2.2.0-beta.1 && sudo /opt/tehas/bootstrap.sh plugins <user> --repo <owner/name>
  ```

  If `/opt/tehas` is there already, run `sudo git -C /opt/tehas fetch --tags origin` in place of the first one. Do not leave the checkout out: a copy of an older version takes the files of the adapter host away again. Clone without a token in the address: every account on the host can read it there. Then reboot, or end every session of that user with `sudo loginctl terminate-user <user>` and log in again. Either one ends the cycles that run. On a new host run `tehas setup` once more after that, which starts the dispatcher. `tehas update` prints these lines with the names of your host filled in.
- When the update prints a line that begins with `later:` and names `bootstrap.sh user`, run that command as the tehas user once the update has finished. The way back can print it too.
- Then run `tehas adapter check`, and `tehas limit clear` to let work start again after the drain.
- On a host with `TEHAS_ADAPTER_UPSTREAM` set, an update from 2.1 that was cut in the middle ends each time with `no token was minted through the upstream`, and a `GH_TOKEN` in the shell does not help. Put the new adapter in place by hand, with the instance's id, the name of its file in `/etc/tehas/instances`, for `ID`, and update again (tehas-app/tehas-factory#5625):

  ```
  cp -R --remove-destination ~/tehas/current/libexec/tehas-adapter ~/tehas/current/libexec/adapter ~/tehas/libexec/
  sudo /usr/bin/systemctl restart tehas-ad-ID.service
  tehas update --to v2.2.0-beta.1
  ```
- From v2.2.0-alpha.13 to alpha.16: the update to this release was not tried. Set the test host up anew with this version.
- A factory behind an industry stays where it is for now. It needs tehas-industry v2.2.0-beta.1, which comes after this release. Upgrade the industry first, once it is out.
- When a sign-in behind an industry fails, the log of the adapter host names the cause: `sign-in: upstream request unformed` means that the industry is too old, `sign-in: upstream does not serve it` that it holds no sign-in client: set `INDUSTRY_GITHUB_CLIENT_ID` and `INDUSTRY_GITHUB_CLIENT_SECRET` with `industry secrets set`.
- Where plugins are on, `~/.config/tehas` has to be a folder of the tehas user with mode 700, and the App's client id and secret in it plain files with mode 600. The plugin gate refuses anything wider (tehas-app/tehas-factory#5473).
- Nothing has to be renamed now. Rename the settings and the files when it suits you, before 2.3.
- A script that calls `tehasbot github-token` or `adapter-token` with `--access` uses `--read`.
- A sandbox image of your own needs the helper `tehas-git-credential`.
- If you write a plugin or a site of your own, the plugin port has changed: see `host/docs/contract.md`.

## v2.2.0-alpha.16 (2026-12-20)

The sixteenth and last alpha of the 2.2 line. From here on the interfaces stay as they are. A factory without an industry gets its way to GitHub, the factory itself judges who may start work, and one program asks for tokens. For test hosts only.

### Changes

- What an account may do on the project is read by the factory itself, with its own token. The plugin's word can lower the answer and never raise it, so a mistake in a plugin cannot let a stranger start work (tehas-app/tehas-factory#5243)
- A factory that stands alone, without an industry, gets its adapter host and the files that lead its programs there. Before, they were written only where an industry was named, and such a factory could not reach GitHub at all. Its own token on that way is still missing, see below (tehas-app/tehas-factory#5598, tehas-app/tehas-factory#5244)
- `tehas update` ends with the command to run when one of those files is missing, and names the file (tehas-app/tehas-factory#5598)
- One program asks for GitHub tokens, `tehasbot adapter-token`, with one row for each use: `--cycle`, `--session`, `--read`, and the host's own without a word. `--access`, `--release` and `--login` are gone and answer what to use instead. A token that GitHub gives for another project than the recorded one is dropped (tehas-app/tehas-factory#5226)
- `tehas dev token <login>` is back: a development session can act on GitHub as you, with a user token of the App that you bring. It is kept only while a session of that login runs (tehas-app/tehas-factory#5239)
- The files attached to an issue come down through the adapter host, with read access alone, and the program that hands them to an agent holds no token any more. A link it does not fetch is named, with the reason. A file is fetched by its real name, `Cargo.lock` or `.env.example` too (tehas-app/tehas-factory#5486, tehas-app/tehas-plugin-github#295)
- `tehas setup` and `tehas init-product` run git with a token of their own for each call, and nothing of your own git settings or your environment is used for it (tehas-app/tehas-factory#5560)
- A first install from a release package makes the labels of the project with the factory's own token. It found none before (tehas-app/tehas-factory#5566)
- The links that `tehas status`, `tehas history` and the plans show come from what GitHub answers, not from a pattern in the text. A link that could not be read is left out (tehas-app/tehas-factory#5236)
- A request that got no answer is told as failed, never as an empty list (tehas-app/tehas-factory#5585)
- When a pull request that holds an issue back has no short name, the line that says so shows its address instead of nothing (tehas-app/tehas-factory#5585)
- Behind an industry: the factory learns from it whether the App is installed and what it may do, making a token works, and the gateway holds each address to the kind of value its rule names (tehas-app/tehas-industry#3100, tehas-app/tehas-factory#5589, tehas-app/tehas-factory#5570)
- A sign in may return to an address on plain http, for a page on your own network (tehas-app/tehas-factory#5583)
- The install checks the folder of container tools that came with a release before it writes anything (tehas-app/tehas-factory#5531)
- The list of calls that a plugin may make can name six more kinds of value: `sha`, `ref`, `label`, `datetime`, `bool` and `cursor`. The kind `id` is gone from the contract, no program ever took it (tehas-app/tehas-factory#5595)
- A plugin that fetches files by their name passes the vetting. The kind `filename` stood in the contract, but the programs that read the list did not know it (tehas-app/tehas-factory#5600)
- The release runs on the github plugin v2.0.0-alpha.15

### Known issues

- The dispatcher cannot read its queue through the adapter host: the host refuses the question, every poll ends with an error and no work starts. The same is true of the single ticket, its blockers and its parts, the checks of a branch and the searches (tehas-app/tehas-factory#5608, tehas-app/tehas-factory#5604).
- Opening a pull request with files through the adapter host is refused (tehas-app/tehas-plugin-github#304, tehas-app/tehas-factory#5609).
- When that is mended, a project with more than 25 open issues is still not read (tehas-app/tehas-plugin-github#300, tehas-app/tehas-plugin-github#301).
- An industry on this plugin cannot read its queue, and a hold set in the workshop is neither kept nor read (tehas-app/tehas-plugin-github#299, tehas-app/tehas-plugin-github#300).
- With `TEHAS_PLUGIN_ACCESS=read` or `triage` nobody gets into the pages of a plugin (tehas-app/tehas-factory#5603).
- A factory without an industry gets no token for the calls of its dispatcher and its cycles yet, so it does no work on its own. The commands that ask GitHub, as `tehas labels` and `tehas epics`, do not reach it there either (tehas-app/tehas-factory#5237, tehas-app/tehas-factory#5244).
- The MCP server gives no links to issues and pull requests (tehas-app/tehas-factory#5606).
- Making a new App in `tehas setup` does not work on the new calls yet (tehas-app/tehas-factory#5240).
- Nothing can be done as a person through the adapter host yet, except in a development session as above (tehas-app/tehas-factory#5591).
- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone (tehas-app/tehas-factory#5533).
- On a host that runs a v2.2.0 alpha from alpha.13 on, this one too, `tehas update` cannot list the releases, with `--to` too: the plugin reads 100 of them and there are more (tehas-app/tehas-plugin-github#301).

### Adopter action

- Upgrade a test host only. From a v2.1 release: `tehas update --to v2.2.0-alpha.16`. From an earlier v2.2.0 alpha: check out the tag `v2.2.0-alpha.16` in a clone of tehas-factory and run `./install.sh` there, see the known issues. `latest` never points at a pre-release.
- There is no way back on the same data: the state store moves to a new version, which an older program refuses to open. Keep a copy of `state/` if you may want to return.
- Run the command that `tehas update` prints at its end, `sudo bootstrap.sh plugins <user>`. After a fresh install run it too, with `--repo <owner/name>`: the install does not say so yet (tehas-app/tehas-factory#5605). Then log in again. Without the adapter host no attached file comes down and no call reaches GitHub.
- A script that calls `tehasbot adapter-token --access` uses `--read`. The plugin port has changed for anyone who writes a plugin or a site of their own: see `host/docs/contract.md`.

## v2.2.0-alpha.15 (2026-12-19)

The fifteenth alpha of the 2.2 line. Agents can file, edit and comment on issues with `gh` again, and an issue that is updated from a plan keeps its whole text. For test hosts only: interfaces may still change between alphas.

### Changes

- `gh issue create`, `edit` and `comment` work again in the container of a cycle: they go to the host, which writes for the agent. The project may be named in any place, and `gh issue new` is `create`. What the host cannot carry, a label for example, is refused in one line that names `tehas-ask`. Needs a new sandbox image, see below (tehas-app/tehas-factory#5569)
- Updating an issue from a drafted plan keeps the whole old text in its comment, and a `pi-spec v1` block that a person wrote stays in the issue. The fourteenth alpha read the first 200 characters alone (tehas-app/tehas-factory#5577)
- `TEHAS_ADAPTER` takes the plugin name of the default adapter, `github`, which does what leaving the line out does. Every other value is refused with a line that names this one (tehas-app/tehas-factory#5094)
- `tehas status` asks for a part of the queue once more when GitHub does not answer for a moment, as long as the time of the run allows it (tehas-app/tehas-factory#5176)
- `tehas status` shows the number of calls of the last poll as `calls`, and `tehas api` prints it under that name. The old name `gh` stays beside it there with the same figure for all of 2.x (tehas-app/tehas-factory#5251)
- A start without the attachment checker asks the adapter host for the issue's whole text when it looks for images, so a file that is linked at the end of a long text is seen (tehas-app/tehas-factory#5191)
- The analytics program waits while another one that writes makes progress, up to thirty seconds without any. The programs that run it stop it after five seconds as before, so on a slow disk an event can still be lost, with a WARN line in the log (tehas-app/tehas-factory#5573)
- The tool that tags a release moves the pinned tools again. It had skipped that step without a word (tehas-app/tehas-factory#5195)

### Known issues

- Signing in on the page of the plugin gate was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- `tehas login` with a token of your own, and making the App in `tehas setup` through the adapter host, do not work on the new calls yet (tehas-app/tehas-factory#5239, tehas-app/tehas-factory#5240).
- The program that hands an agent the files attached to a text does not ask the adapter host for them yet (tehas-app/tehas-factory#5486).
- An issue that has a comment somebody edited is held wherever a rule needs its comments, such as a question that waits for an answer: the plugin cannot say yet who made the edit and refuses the read (tehas-app/tehas-factory#5100).

### Adopter action

- Upgrade a test host only: `tehas update --to v2.2.0-alpha.15`. A host on the tenth to the thirteenth alpha installs this one from its package by hand. `latest` never points at a pre-release.
- Build the sandbox image anew after the update, with `~/tehas/sandbox/build.sh`. The update does not do it by itself this time, and until then `gh` in the container is the old one.
- A factory behind an industry needs tehas-industry v2.2.0-alpha.10. Upgrade the industry first.

## v2.2.0-alpha.14 (2026-12-19)

The fourteenth alpha of the 2.2 line. The adapter host answers the calls that make tokens and sign people in, `tehas update` downloads the next release through the adapter host, and no container holds a GitHub token in its environment any more. For test hosts only: interfaces may still change between alphas.

### Changes

- The adapter host answers the five credential calls: it makes a token for exactly one project, reads the App and its groups, completes a sign in and takes over a new App. The plugin names the request and never sees a token, a key or a code. Each request of a call leaves once, and an answer that proves less than it should is refused whole. This was run against recorded answers of GitHub and not yet against GitHub itself (tehas-app/tehas-factory#5533)
- The release runs on the github plugin v2.0.0-alpha.12 (tehas-app/tehas-factory#5182)
- `tehas update` can download a release through the adapter host again, behind an industry and without one, whatever the size of the package up to its limit. From this alpha on a host brings itself to the next one (tehas-app/tehas-factory#5557, tehas-app/tehas-factory#5526)
- The adapter host follows the signed address that GitHub's file store gives for a download. Only the rows for downloads may do so, the address is held to a size, and no record or log shows its key (tehas-app/tehas-factory#5526)
- No container is given a GitHub token in its environment. Git signs from two files that are mounted read-only, the token and the name that goes with it, and the helper in the image answers for the project's own site alone (tehas-app/tehas-factory#5203)
- A start asks the sandbox image first whether it carries that helper. With an older image it stops before anything begins and names the command that builds a new one (tehas-app/tehas-factory#5203)
- `tehas setup` asks the adapter host whether the person in `TEHAS_ASSIGNEE` can be assigned issues, before it clones anything. Without an adapter host it stops and says what to do (tehas-app/tehas-factory#5560)
- On a first install from a release package, the labels are made with the factory's own token. The setup found none before (tehas-app/tehas-factory#5566)
- What tehas says about a failed call comes from the kind of the failure and no longer from GitHub's own words: a limit and until when, a refusal, a site that does not answer (tehas-app/tehas-factory#5232)

### Known issues

- Signing in on the page of the plugin gate asks the adapter host again; the alphas before refused it. It was run against recorded answers of GitHub alone, so please try it on a test host first (tehas-app/tehas-factory#5533).
- `tehas login` with a token of your own, and making the App in `tehas setup` through the adapter host, do not work on the new calls yet (tehas-app/tehas-factory#5239, tehas-app/tehas-factory#5240).
- An agent in the container of a cycle cannot file, edit or comment on an issue with `gh`: the host refuses the request. `tehas-ask` in the container does it. This is so since the sixth alpha (tehas-app/tehas-factory#5569).
- The program that hands an agent the files attached to a text does not ask the adapter host for them yet (tehas-app/tehas-factory#5486).
- `tehas status` asks each part once. When GitHub does not answer for a moment, that part stays old until the next run (tehas-app/tehas-factory#5176).
- `TEHAS_ADAPTER` takes no value yet, not even the name of the default adapter (tehas-app/tehas-factory#5094).

### Adopter action

- Upgrade a test host only. A host that runs the tenth alpha or a later one installs this one from its package by hand, for its own version cannot download it yet. From 2.1 use `tehas update --to v2.2.0-alpha.14`. `latest` never points at a pre-release.
- If a start says that the sandbox image is older than the host, build it with `~/tehas/sandbox/build.sh`. Until then no cycle, planning turn or `tehas dev` session starts. An image of your own needs the helper `tehas-git-credential` too.
- A factory behind an industry needs tehas-industry v2.2.0-alpha.10. Upgrade the industry first.

## v2.2.0-alpha.13 (2026-12-18)

The thirteenth alpha of the 2.2 line. A sandbox that could not push no longer stops the factory for good, the dispatcher and a running cycle have no `gh` road left, and a token is asked for exactly one project. For test hosts only: interfaces may still change between alphas.

### Changes

- When a sandbox could not push, the dispatcher lets one start go once the record of it is ten minutes old, and that start asks again. If the push works, the queue goes on by itself. The dispatcher runs no check of its own any more, and the setting `TEHAS_PUSH_PROBE_CMD` is gone (tehas-app/tehas-factory#5231)
- Where no adapter host serves the project, the dispatcher's poll stops before it takes the lock, and says what to set up. An issue write of a running cycle is refused there in the same way. Neither of them falls back to `gh` (tehas-app/tehas-factory#5522)
- The adapter host refuses to ask for a token that names no project, more than one, or another one than the call is about. The row of the plugin used a word that GitHub does not read; no released program uses that row yet (tehas-app/tehas-factory#5533)
- A gateway lets a request through that the adapter host would send itself: a file name with a space or an accent, a branch name with a slash, a search in the project. It refused them before (tehas-app/tehas-factory#5551)
- The adapter host may carry the factory's token to a site that has no credential of its own, but only on the exact download row the vetted entry names, and never along a redirect (tehas-app/tehas-factory#5515)
- The release names in `api/plugins-hosts` from which git hosts the library of a plugin may be fetched. The vetting and the fetch both read it now; they held the host in the code before (tehas-app/tehas-factory#5087)
- Each signer in `api/plugins-signers` names the web address that its certificate writes before the repository. A signer without one is refused; the address stood in the code before (tehas-app/tehas-factory#5087)
- The recorded answers of GitHub leave the factory. The plugin holds what they showed (tehas-app/tehas-factory#5225)

### Known issues

- Signing in and every other credential call are refused: the host does not find them in the plugin's table yet (tehas-app/tehas-factory#5533).
- No attachment of a text arrives yet: the adapter host does not plan the download rows (tehas-app/tehas-factory#5557, tehas-app/tehas-factory#5526).
- `tehas update` on a host that runs the tenth alpha or a later one cannot download the next release through the adapter host. Install the next one from its package by hand. Coming from 2.1 is not affected (tehas-app/tehas-factory#5526, tehas-app/tehas-factory#5557).

### Adopter action

- Upgrade a test host only, and name the version: `tehas update --to v2.2.0-alpha.13`. `latest` never points at a pre-release. A host that runs the tenth alpha or a later one installs this one from its package by hand.
- If `state/push-fault.json` was removed by hand because of the known issue of the twelfth alpha, nothing more is needed. It need not be removed any more.
- Remove `TEHAS_PUSH_PROBE_CMD` from the settings if it was set. Nothing reads it, and tehas warns of it.
- A factory behind an industry stays where it is: it needs tehas-industry v2.2.0-alpha.10, which follows this alpha. Upgrade the industry first, once it is out.
- Coming from 2.1 or from an alpha before the tenth, do first what the section of v2.2.0-alpha.10 asks.

## v2.2.0-alpha.12 (2026-12-18)

The twelfth alpha of the 2.2 line. The dispatcher's poll needs no `gh`, the adapter host checks every value it puts into an address, and git in a container gets a credential helper of its own. For test hosts only: interfaces may still change between alphas.

### Changes

- The dispatcher's poll runs no `gh` any more. Where no adapter host serves the tickets, a record that needs one waits and the step says that the issue could not be read (tehas-app/tehas-factory#5224)
- The adapter host checks each value it fills into a row of a plugin's reach against the type the row declares. It refuses a type it does not know, and a value that would change the shape of an address (tehas-app/tehas-factory#5533)
- The image carries `tehas-git-credential`, a credential helper for git that answers for one origin alone. Git does not ask it yet (tehas-app/tehas-factory#5203)
- The folder with a container's token is mounted at `/run/tehas/adapter`, beside `/run/tehas/github`, which stays for images of before (tehas-app/tehas-factory#5203)
- `api/plugins-hosts` is a new file of the release. It names each git host a plugin may be distributed from. The release reads its own remote through it (tehas-app/tehas-factory#5087)
- The factory runs on the github plugin v2.0.0-alpha.11. Its entry names the stores that GitHub sends a download on to, and the addresses of the files and pictures a text links to. A project with a dot in its name, or an owner that begins with a digit, is no longer refused by the entry (tehas-app/tehas-factory#5070)

### Known issues

- Signing in and every other credential call are refused: the host does not find them in the plugin's table yet (tehas-app/tehas-factory#5533).
- No attachment of a text arrives yet. The entry names their addresses now, and the host follows in a later alpha (tehas-app/tehas-factory#5515, tehas-app/tehas-factory#5526).
- `tehas update` on a host that runs the tenth alpha or a later one cannot download the next release through the adapter host: the host refuses the address GitHub sends the download on to. Install the next one from its package by hand. Coming from 2.1 is not affected (tehas-app/tehas-factory#5526).
- A host whose sandbox once could not push starts no cycle again by itself. When the cause is cured, remove `state/push-fault.json` in the factory's home (tehas-app/tehas-factory#5231).

### Adopter action

- Upgrade a test host only, and name the version: `tehas update --to v2.2.0-alpha.12`. `latest` never points at a pre-release. A host that runs the tenth or the eleventh alpha installs this one from its package by hand.
- A factory behind an industry stays where it is: it needs tehas-industry v2.2.0-alpha.10, which is not out yet. Upgrade the industry first, once it is.
- The sandbox image is built anew with this upgrade.
- Coming from 2.1 or from an alpha before the tenth, do first what the section of v2.2.0-alpha.10 asks.

## v2.2.0-alpha.11 (2026-12-18)

The eleventh alpha of the 2.2 line. The dispatcher and two panels of the console read through the adapter, a factory behind an industry speaks the second version of its protocol, and the crate that tehas-industry links builds again. For test hosts only: interfaces may still change between alphas.

### Changes

- The tickets panel and the epics panel of the console read through the adapter. The tickets panel takes at most two hundred items of each kind in a poll and leaves the rest for the next one. The epics panel reads at most a thousand open tickets with their parts (tehas-app/tehas-factory#5234)
- The dispatcher reads the repository's name, the pull requests that wait for a refresh, what happened on each, and the history of an issue through the adapter (tehas-app/tehas-factory#5219)
- The adapter host speaks version 2 of the protocol to an industry, and no other version. A request names the kind of its credential, and one under the App's credential names its scope (tehas-app/tehas-factory#5227)
- A release can carry a plugin's kit, and the image build installs it. No plugin ships one yet (tehas-app/tehas-factory#5201)
- For plugins: a row of the reach can give a variable the type `tag`, one plain segment of a path (tehas-app/tehas-factory#5523)
- The sign in page, the page of a ticket and the refusal about pinned labels name the provider by the label of the release's default entry. The texts read as before (tehas-app/tehas-factory#5241)
- `tehas-adapter-api` builds without its component half again, as tehas-industry links it (tehas-app/tehas-industry#2919)
- wasmtime goes to 51.0.2, for three advisories against 51.0.1: RUSTSEC-2026-0691, RUSTSEC-2026-0692 and RUSTSEC-2026-0693

### Known issues

- Signing in and every other credential call are refused: the host does not find them in the plugin's table yet (tehas-app/tehas-factory#5533).
- `tehas update` on a host that runs the tenth alpha or this one cannot download the next release through the adapter host: the host refuses the address GitHub sends the download on to. Install the next one from its package by hand. Coming from 2.1 is not affected (tehas-app/tehas-factory#5526).
- Where no adapter host serves the tickets, `tehas start` cannot approve an open issue or withdraw an approval. It stops and starts nothing (tehas-app/tehas-factory#5079).
- A first install does not carry over a pause set on the old control issue. Pause the host by hand after it (tehas-app/tehas-factory#5079).
- Where the adapter's program is not installed, a fresh install does not make the `tehas:ready` label. Make it by hand before the first issue is labelled (tehas-app/tehas-factory#5181).
- Where it is not installed, `tehas refresh --pr` stops with exit 78 and says what it needs (tehas-app/tehas-factory#5062).

### Adopter action

- Upgrade a test host only, and name the version: `tehas update --to v2.2.0-alpha.11`. `latest` never points at a pre-release. A host that runs the tenth alpha installs this one from its package by hand.
- A factory behind an industry stays where it is for now: this alpha needs an industry that serves version 2 of the protocol, and tehas-industry v2.2.0-alpha.9 does not. Upgrade the industry to v2.2.0-alpha.10 first, once it is out.
- The sandbox image is built anew with this upgrade.
- Coming from 2.1 or from an alpha before the tenth, do first what the section of v2.2.0-alpha.10 asks.

## v2.2.0-alpha.10 (2026-12-18)

The tenth alpha of the 2.2 line. The ninth published no packages, so this one carries its changes too. The built-in GitHub code host is gone, the factory runs on the github plugin v2.0.0-alpha.10, and the public names that said GitHub say adapter now. For test hosts only: interfaces may still change between alphas.

### Changes

- The built-in GitHub code host is gone. What read it reads the operator's adapter host (tehas-app/tehas-factory#5448)
- The factory runs on the github plugin v2.0.0-alpha.10, and its entry carries the name people see. The adapter host starts on the published package, and a test proves it (tehas-app/tehas-factory#5070)
- The public names take the adapter's name: `tehas github` is `tehas adapter`, `tehasbot github-token` is `tehasbot adapter-token`, the settings `TEHAS_GITHUB_*` are `TEHAS_ADAPTER_*`, and the files `github-app.*` of the config folder are `adapter-app.*`. Every old name is read until 2.3, with one notice that names the new one. Where both stand, the new name wins (tehas-app/tehas-factory#5183)
- `tehas github writes` ends with exit 1 and says why: the factory keeps no list of those writes any more (tehas-app/tehas-factory#5183)
- `checks.adapter` of the health report carries the failed calls of the last ten minutes, which stood in `checks.github`. A health file of an older release is still read (tehas-app/tehas-factory#5184)
- The last poll in `tehas api --json` gains an `adapter` figure, the calls made through the adapter. Its `gh` figure counts them too, as before (tehas-app/tehas-factory#5185)
- `tehas plan` files a plan through the operator's adapter host, and its answer shows what it filed on any code host (tehas-app/tehas-factory#5448)
- `tehas update` carries a pause set on the control issue again, through the adapter host. A host without one updates nothing (tehas-app/tehas-factory#5448)
- `tehas refresh --pr` reads the pull request and its issue through the adapter (tehas-app/tehas-factory#5062)
- The installation makes the labels and records the user ids through the adapter, where the host carries its program (tehas-app/tehas-factory#5235)
- The console reads the newest release through the adapter host, so its update page shows it again (tehas-app/tehas-factory#5218)
- The dispatcher no longer settles what a 1.x host left in its journal. A row with no write to read stays open, and each poll says so (tehas-app/tehas-factory#5063)
- The adapter host can hold a socket for an agent that runs as a user of its own. Nothing sets it up yet (tehas-app/tehas-factory#5238)
- The adapter host refuses the code host's remote where the setting `TEHAS_REPO` names no repository (tehas-app/tehas-factory#5412)
- Every credential call goes through the credential port, the sign in of the plugin gate among them (tehas-app/tehas-factory#5179, tehas-app/tehas-factory#5230)
- The plugin gate takes the App's client files only as a file and folder of the host's user alone (tehas-app/tehas-factory#5473)
- For plugins: a plugin must export the credential interface, and one built before that is refused. The site answers which items a text names, which project a remote belongs to, the address of a page, whether a text holds a marker, and the address to write a commit author from (tehas-app/tehas-factory#5223)
- For plugins: a route table can name the site's own words for the kinds of history events, and the host refuses a kind it does not name (tehas-app/tehas-factory#5391, tehas-app/tehas-factory#5458)
- For plugins: a route table can name the values the host fills in for a sign in, `word`, `client`, `code` and `link`. The host loads such a route and never lets the plugin send it (tehas-app/tehas-factory#5070)
- For plugins: the manifest can name a kit, what the plugin brings into the container. Nothing packs or installs one yet (tehas-app/tehas-factory#5201)
- In a checkout, `cargo xtask adapter-vet` writes the entry of the adapter from its released package, `cargo xtask adapter-fetch` gets the pinned files, and the pins task reads releases and tags again (tehas-app/tehas-factory#5177, tehas-app/tehas-factory#5199, tehas-app/tehas-factory#5444)

### Known issues

- Signing in and every other credential call are refused: the plugin does not serve them yet.
- Where no adapter host serves the tickets, `tehas start` cannot approve an open issue or withdraw an approval. It stops and starts nothing (tehas-app/tehas-factory#5079).
- `tehas update` on a host that already runs this alpha cannot download the next release through the adapter host: the host refuses the address GitHub sends the download on to. Install the next one from its package by hand. Coming from 2.1 is not affected (tehas-app/tehas-factory#5526).
- A first install does not carry over a pause set on the old control issue. Pause the host by hand after it (tehas-app/tehas-factory#5079).
- Where the adapter's program is not installed, a fresh install does not make the `tehas:ready` label. Make it by hand before the first issue is labelled (tehas-app/tehas-factory#5181).
- Where it is not installed, `tehas refresh --pr` stops with exit 78 and says what it needs (tehas-app/tehas-factory#5062).

### Adopter action

- Upgrade a test host only, and name the version: `tehas update --to v2.2.0-alpha.10`. `latest` never points at a pre-release.
- Set up the adapter host first: from root's own copy of the platform at this version, run `sudo ./bootstrap.sh plugins <user>`. Without it nothing on GitHub is read, and the plugin gate stops.
- Where plugins are on, `~/.config/tehas` has to be a folder of the host's user with mode 700, and the App's client id and secret in it plain files with mode 600. The plugin gate refuses a link or anything wider. The files of 2.1 are read under their old names.
- Nothing has to be renamed now. Rename the settings and the files when it suits you, before 2.3.
- A host that comes from 1.x with a write in flight may see one comment twice.
- If you write a plugin, put the types `word`, `client`, `code` and `link` only on a variable whose source is `instance`, `taken` or `holder`, on their own, never in a list and never optional. A table that does otherwise is refused whole.
- If you pin a new adapter release in a checkout, let `cargo xtask adapter-vet --write` write the entry and the pin. Do not type them.

## v2.2.0-alpha.9 (2026-12-18)

The ninth alpha of the 2.2 line. It published no packages: its changes stand in the tenth alpha. The built-in GitHub code host is gone from the factory: filing a plan and the pause carried by an update now go through the operator's adapter host, the route table reads the credential words the plugin writes, and every credential call goes through the credential port. For test hosts only: interfaces may still change between alphas.

### Changes

- The built-in GitHub code host leaves the workspace: the crate, its member and dependency lines and its lock entries go, and what read the code host directly reads the operator's adapter host (tehas-app/tehas-factory#5448)
- `tehas plan` files a drafted plan through the operator's adapter host, and the filed link reaches the turn's answer: the answer's filed list no longer recognises only the built-in code host's addresses, so a plan filed on the operator's own code host shows what it filed (tehas-app/tehas-factory#5448)
- `tehas update`'s carry reads its control issue through the operator's adapter host again: on a host that serves the tickets port, a pause mark carried on the control issue pauses updates as it did before the built-in code host left; a host with no site still fails closed (tehas-app/tehas-factory#5448)
- The adapter's default name comes from the release's own entries (tehas-app/tehas-factory#5442)
- The route table reads the credential source words and the names the plugin writes (tehas-app/tehas-factory#5470)
- The credential calls of the gate, the desk, the socket and the client move onto the credential port, and Identity gives up its four token methods (tehas-app/tehas-factory#5179)
- The gate's sign in exchange goes through the credential port on its own socket, and stays off until a plugin entry asks for it (tehas-app/tehas-factory#5230)

### Known issues

- Signing in does not complete yet: the gate's exchange is in this release, but the default plugin entry does not turn it on (tehas-app/tehas-factory#5230).
- Where no adapter host serves the tickets, tehas start cannot approve an open issue from the host or withdraw a waiting approval; it stops and starts nothing (tehas-app/tehas-factory#5079).
- A first install does not carry a pause set on the old control issue over to the host: pause the host by hand after the install (tehas-app/tehas-factory#5079).
- A fresh install no longer makes the tehas:ready label in the repository: make it by hand before the first issue is labelled (tehas-app/tehas-factory#5181).
- The update page of the console does not read the newest release yet (tehas-app/tehas-factory#5218).
- The pins task of the checkout refuses its reads of releases and tags (tehas-app/tehas-factory#5444).

### Adopter action

- Upgrade a test host only, and name the version: `tehas update --to v2.2.0-alpha.9`. `latest` never points at a pre-release.

## v2.2.0-alpha.8 (2026-12-17)

The eighth alpha of the 2.2 line. The factory learns the carried route-variable word, the retry budget holds its retried read rules in the core, the adapter child host serves one peer under its own fence, files stream from the wire to the caller under the call's own bound, the release ships a package named for the factory beside the older one, the adapter's pin and replay fixture follow the github plugin's sixth alpha, and the pins of outside tools become a release task of the checkout. For test hosts only: interfaces may still change between alphas.

### Changes

- The factory learns the route-variable source word carried, the one figure a write takes from the answer of a read this very call made (tehas-app/tehas-factory#5395)
- The retry budget keeps its retried read rules in the core (tehas-app/tehas-factory#5424)
- The adapter child host serves one peer under its own fence (tehas-app/tehas-factory#5407)
- An attachment, a release file and an archive now cross from the network to the caller as a stream: the bytes pass on chunk by chunk under the call's own bound, and the secret check reads them as they come, instead of the whole file standing in memory at every step (tehas-app/tehas-factory#5438)
- The release package ships as tehas-factory with a top folder of that name, beside the older top folder for hosts of 2.0 and 2.1 (tehas-app/tehas-factory#5399)
- The pin of the adapter component ships the github plugin v2.0.0-alpha.6 (tehas-app/tehas-factory#5433)
- The adapter's replay fixture follows the github plugin's sixth alpha (tehas-app/tehas-factory#5435)
- The pins of outside tools become a release task of the checkout (tehas-app/tehas-factory#5440)

### Known issues

- Three laws of the cycle program stand red on the alpha red list while their start comments wait to be read as write records on the fake.
- The release read of the console update command stands red on the alpha red list until its change brings it onto the plugin's answers.
- tehas-app/tehas-factory#5218 lands after this tag, so the console update read stays red here.
- The suites that read the built-in github code stand red on the tip while the move carries that code into the plugin, and leave with it (tehas-app/tehas-factory#5433, tehas-app/tehas-factory#5435). Nothing else is known.

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.8), since latest never points at a pre-release.

## v2.2.0-alpha.7 (2026-12-17)

The seventh alpha of the 2.2 line. The served worlds grow: the park and the cycle approval answer from a served world, the console test harness serves the fake beside the stub, the console answer verb and the direct write roads retire into the host's own gh shim, the manifest schema admits the two identity value types, and the code host remote is held to the instance's project. For test hosts only: interfaces may still change between alphas.

### Changes

- The bound of a caller stands as one scope word (tehas-app/tehas-factory#5393)
- The park laws answer from a served world (tehas-app/tehas-factory#5400)
- The cycle approval laws answer from a served world (tehas-app/tehas-factory#5403)
- The verify report and the ask test pass the shell lint (tehas-app/tehas-factory#5404)
- The console test harness serves the fake beside the stub (tehas-app/tehas-factory#5408)
- The console answer verb and the direct write roads retire, the refusal of a write on a refused host moving into the host's own gh shim (tehas-app/tehas-factory#5402)
- The manifest schema admits the two identity value types beside the seven shapes, both shipped copies riding the one pattern line as the standing reach law demands (tehas-app/tehas-factory#5409)
- The code host remote is held to the instance's project, and a refused remote ends as a configuration error (tehas-app/tehas-factory#5420)

### Known issues

- Three laws of the cycle program stand red on the alpha red list while their start comments wait to be read as write records on the fake. Nothing else is known.

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.7), since latest never points at a pre-release.

## v2.2.0-alpha.6 (2026-12-17)

The sixth alpha of the 2.2 line. The console holds no person token and drops its own release reads, the neutral adapter host loads its table on the reach of the vetted entry, the dispatch laws answer on the served site with the pinned tool quiet, the preview laws answer the served reads, the list read fills its states, labels and milestones by the pinned table, and the image and sign-in rows close on the plugin's answers. For test hosts only: interfaces may still change between alphas.

### Changes

- The console drops its own release reads on another project: the pins script and the console verb that asked it leave whole, and the tag gate treats their absence as a skip (tehas-app/tehas-factory#5370).
- The tag release test fixture carries the head the freeze gate wants, a new case moves the pin to a plugin alpha and refuses the release candidate before any call, and the shell line ceiling follows the measured tree (tehas-app/tehas-factory#5376).
- The neutral adapter host loads its table on the reach of the vetted entry and refuses it at load when the reach does not hold it or a load law breaks, a persisted route must end on the document word plain with every escaped, slashed or dot spelling refused, and the laws read the entry's own words from fixtures beside the table files (tehas-app/tehas-factory#5375).
- The returned dispatch laws read the served site with the pinned tool quiet, closing the nineteen red dispatch rows (tehas-app/tehas-factory#5382).
- The image fix moves the served fake onto the plugin replies, closing the four image laws of the development suite (tehas-app/tehas-factory#5383).
- The sign-in cut leaves the console holding no person token, and the seven development laws return with the credential port kept for its own follow-up (tehas-app/tehas-factory#5384).
- The relay law writes the named field format alone, the sandbox ask tool and its test land beside it, and the ceiling on counted test lines rises to 26432 (tehas-app/tehas-factory#5386).
- The list read fills the states, labels and milestone words by the names the pinned table gives its list operation, the recent and count searches reach the plugin with no filter word, and six new laws pin the fills (tehas-app/tehas-factory#5387).
- The preview realm reads its list, its head, its remote and the sweep's one question per number from the served code host: ten law files bind a served world and their rows leave the alpha list, with the label answers compared against the head the fake says it answered (tehas-app/tehas-factory#5390).

### Known issues

- The code host's own law suite stands red at 308 tests while its reads finish moving onto the plugin's answers, until the interface and chain passes land.
- The console's four work laws stand red, and the release feed laws return with their follow-up change before the first beta.

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.6), since latest never points at a pre-release.

## v2.2.0-alpha.5 (2026-12-17)

The fifth alpha of the 2.2 line. The credential rows of the reach and the edge that fills, proves and takes, the gate, mcp, dispatch, cycle, relay and plan programs answer on the plugin's answers alone, a release carries its adapter route table beside its component, an egress instance reaches the code host out of the box, and the candidate and the final are held to the plugin release they ship. For test hosts only: interfaces may still change between alphas.

### Changes

- With `TEHAS_EGRESS=on` the code host's part of the proxy's list is no longer compiled in, and a container reaches of the code host what the release's own default entry names in its container hosts (tehas-app/tehas-factory#5086).
- The release's own default entry names the four code host container hosts, so an instance with `TEHAS_EGRESS=on` reaches the code host out of the box with no words added to `TEHAS_EGRESS_HOSTS` (tehas-app/tehas-factory#5357).
- A release carries the adapter's route table and its persisted operations beside its component from the same checked plugin package, and the pack refuses a table whose hash is not the one the default entry of the pinned component names (tehas-app/tehas-factory#5102).
- The credential rows of the reach and the edge that fills, proves and takes (tehas-app/tehas-factory#5336).
- Twelve changes move the gate, the mcp program, the dispatch program, the cycle, the relay and the plan's notices onto the plugin's answers alone, and the tag gate reads the live ledger with its fixture proof (tehas-app/tehas-factory#5359).
- The status snapshot asks the served site its three answers with a retried second handle, and builds the direct way only where no site stands (tehas-app/tehas-factory#5367).
- The fake provider gains the held gate, the call log said once in order, the narrowing of a fault to an item or a mark, and the two world helpers that record no write (tehas-app/tehas-factory#5368).
- Pi's tree takes semver 7.8.6, the release that fixes the range parsing advisory (tehas-app/tehas-factory#5260).
- The release candidate and the final are held to the plugin release they ship: the pin and the default entry name it, the vetted list reads the alpha suffix beside beta and rc, and the tag gate names the alpha package in its entry laws (tehas-app/tehas-factory#5371).

### Known issues

- The code host's own law suite stands red at 308 tests while its reads finish moving onto the plugin's answers, one row on the factory cut ledger with the interface and chain passes as its cure.
- The preview authors laws stand red at 196 tests until their cure lands (tehas-app/tehas-factory#5362), and the console's twelve work laws stand red on the work rows of the cut ledger.

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.5), since latest never points at a pre-release.

## v2.2.0-alpha.4 (2026-12-16)

The fourth alpha of the 2.2 line. The adapter reads its recorded answers off the plugin's corpus, the cycle program and the console wiring answer through the operator's site, and the interface pass leaves eighteen uncalled methods behind. For test hosts only: interfaces may still change between alphas.

### Changes

- The corpus file and the recorded answers the adapter host reads move out of the built-in code host (tehas-app/tehas-factory#5318).
- Every call is judged against the reach, each adapter variable against its declared type (tehas-app/tehas-factory#5319).
- The console wiring takes its answers from the operator's site (tehas-app/tehas-factory#5314).
- The cycle program runs on the plugin's answers alone (tehas-app/tehas-factory#5311).
- The factory's copy of the route table carries the three reach words (tehas-app/tehas-factory#5321).
- The core account login forms go provider neutral (tehas-app/tehas-factory#5323).
- The direct wire when no upstream is named (tehas-app/tehas-factory#5316).
- The interface pass: eighteen uncalled methods leave, the adapter world becomes 3.0.0 (tehas-app/tehas-factory#5329).
- Same-tree skip for the checks (tehas-app/tehas-factory#5307).
- Release sandbox tools (tehas-app/tehas-factory#5308).
- Front and poll laws read the site and the store as the host does (tehas-app/tehas-factory#5331).
- The verify gate keeps its test scratch short enough for a socket (tehas-app/tehas-factory#5333).

### Known issues

- The verify run at this head names twelve code host laws red, all twelve standing on the factory cut ledger, each returning with the unit that moves its read onto the plugin's answers.
- Where no site handle answers, the read of an issue for its images refuses, so tehas work, tehas plan and tehas dev start nothing on such a host (tehas-app/tehas-factory#5262).

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.4), since latest never points at a pre-release.

## v2.2.0-alpha.3 (2026-12-16)

The third alpha of the 2.2 line. The GitHub code moves out of the factory into the GitHub plugin, and the parts that now go through the plugin refuse until the plugin serves them. For test hosts only: interfaces may still change between alphas.

### Changes

- The console and cycle laws read the issue through a fake site handle, so their packages pass again (tehas-app/tehas-factory#5315).

### Known issues

- Where no site handle answers, the read of an issue for its images refuses, so tehas work, tehas plan and tehas dev start nothing on such a host (tehas-app/tehas-factory#5262). Zero tests stand red on the red list: the whole-workspace run at this head reported none.

### Adopter action

- Upgrade a test host only, and name the tag (sudo factory upgrade --version v2.2.0-alpha.3), since latest never points at a pre-release.

## v2.1.7 (2026-12-21)

A patch of tehas 2.1 with two changes: a read GitHub refuses is shown with the reason GitHub gives, and a plugin's read of more than 100 recent issues asks GitHub 100 a page. It pairs with tehas-industry v2.1.3 or later.

### Changes

- When GitHub refuses a read, `tehas status`, the health line and the `WARN status` line show the reason GitHub gives, by its error type, in place of `GitHub did not answer`: for example `GitHub refused the read as EXCESSIVE_PAGINATION, more than 100 asked in one page` or `GitHub refused the read as RESOURCE_LIMITS_EXCEEDED`.
- A plugin's read of more than 100 recent issues asks GitHub 100 a page, as GitHub allows.

### Known issues

- A rate limit still says `GitHub did not answer` in `tehas status` and the health line, on any page of a read.
- GitHub's search serves at most 1000 hits, so a read past them says wrongly that there are no more.

### Adopter action

Update as for any patch, with `tehas update`. No setting, store step or host step changes.

## v2.1.6 (2026-12-21)

A patch of tehas 2.1 with one change: a fix of the mask of logs. It pairs with tehas-industry v2.1.3 or later.

### Changes

- A provider key (`sk-`, `sk-proj-`) in a log is hidden whole wherever it stands, also glued to a word, a number or another token. Words with `sk-` inside, such as task- and risk- words, stay whole unless they look like a key.

### Adopter action

Update as for any patch, with `tehas update`. No setting, store step or host step changes.

## v2.1.5 (2026-12-21)

A patch of tehas 2.1 with one change: a fix of the mask of logs. It pairs with tehas-industry v2.1.3 or later.

### Changes

- Tokens glued to one another in a log are now hidden whole: the mask hides a token together with every token that starts inside it and ends past it.

### Adopter action

Update as for any patch, with `tehas update`. No setting, store step or host step changes.

## v2.1.4 (2026-12-20)

A patch of tehas 2.1 with two changes: a fix for instances that run read-only, and an update of wasmtime, the component that runs plugins. It pairs with tehas-industry v2.1.3.

### Changes

- The guard of a read-only instance (`TEHAS_READ_ONLY=on`) reads the arguments of `gh api` more strictly, on the host and in a cycle's container. An `api` call that is not known to write, and that the guard cannot account for word by word, is not run and ends with exit 64 and a line that says why: one with a flag the guard does not know, for example, or with a header that carries a login. A call known to write is refused as before, with exit 0, unless it carries a header that does not pass: then it ends with exit 64 too. The ordinary reads run as before. A graphql query that is no mutation and has the word `mutation` in its own text, as in `repository(name: "mutation-lab")`, is not run and ends with exit 64: give such a name as a field, `-F name=...`, and the query runs. Three more kinds of read end so: a graphql query sent with `-X GET`, where `-X POST` or no method runs; a word `mutation` that the guard cannot place, as in the name of an `--input` file, in the name of a field, in the value of a field with a name like `a[]`, in a field `query` of a call that is not graphql, or as the whole endpoint; and a path of `graphql` itself with that word behind it. A read that names a preview (`-p`, `--preview`) now runs too. An instance that is not read-only is unchanged.
- wasmtime, the component that runs plugins, moves from 51.0.1 to 51.0.2, which fixes three published advisories: RUSTSEC-2026-0691, RUSTSEC-2026-0692 and RUSTSEC-2026-0693.

### Adopter action

None.

## v2.1.3 (2026-12-17)

The last planned patch of tehas 2.1: the 2.1 line takes critical fixes only after it. It pairs with tehas-industry v2.1.3.

### Changes

- The release installer refuses a staging base that is not an absolute
  path, and says why, where before the check of the directories above it
  never ended. A run ended by SIGINT or SIGTERM now removes its staged
  tree under `/var/lib/tehas-install` and ends with status 130 or 143
  (#5034).
- When GitHub gives the host no token, the line now names the repository of `TEHAS_REPO` and says that a rename on GitHub can be the cause, with the setting to change. A repository renamed on GitHub can make the token fail first, and the poll that names the new name never ran, so the line gave no hint of the rename (#5119).
- `tehas setup` runs the follow-ups its install recorded (unit restarts, the docs and edge containers, the labels, the sandbox image) and takes them off the record, so `install.sh --check` after a fresh setup exits 0 instead of saying `Follow-ups: NOT DONE` until `tehas update --pending` ran. With `--no-build` the sandbox image stays owed, as it is not built (#5144).

### Adopter action

None.

## v2.1.2 (2026-12-17)

The first patch of tehas 2.1. There is no tehas v2.1.1: the 2.1.1 patch was tehas-industry v2.1.1 and Obeya v2.0.0 only, so the fixes made since v2.1.0 come here. It pairs with tehas-industry v2.1.2.

### Changes

- A cycle run by pi-rukas 1.0 shows its step lines in `tehas work` again,
  and its analytics count the steps by name. The driver wraps each event
  in a log line; the live view and the analytics now unwrap it, as the
  cycle always did, so a wrapped step names itself instead of showing
  nothing and the notice holds the driver's own words. (#4581)
- A parked issue whose handed-back text ends inside an open code fence now posts its question comment: the park's comment assembly closes the open fence before the markers go in, so the question is no longer refused for an open fence (#4678).
- An analytics opener that finds the database's write lock held now waits
  for it and writes its event, the way the open waits for the database's
  turn. On a busy host an event could be lost before: the opener gave up
  on a lock held past the five seconds and said only that the database
  could not be written. It now waits the open's ten seconds of a silent
  holder, restarting while the holder makes its steps, and the words it
  gives up with name the write and the wait. (#5017)
- `TEHAS_ADAPTER=off` and `TEHAS_ADAPTER=0` load as unset again. The 2.0 manual documented `off` as the default, 2.1.0 refused the documented line with 78, and an instance that had copied it ran no command after the update (#5110). A value that names an adapter, and `on` and `1`, still stop every command with 78 that names the setting.
- On a read-only instance a `gh api` read that carries a header (`-H`, `--header`) or names a host (`--hostname`) now answers, as any other read does. On the host's Rust shim the short `-H` form already read; the long `--header` and `--hostname` forms are what newly read there. The sandbox's shim counted all these calls as writes and answered them with silence, and a reader took the empty answer for data; it reads them as well now (#5110). A call with a method or fields is still refused as a write, whatever headers it carries.
- `tehas resume` now clears the pause flag behind the pause lock, so an
  update running beside a resume can no longer leave its hold standing
  over a host that was just resumed (#5117).
- `tehas pause` opens the flag's lock read-only when it exists and creates
  it only when it does not, so a lock left behind by a pause run as root no
  longer keeps the service account's own pause out with Permission denied
  (#5117).
- An update no longer switches to a release whose sandbox image the
  instance's own `PI_RUKAS_FOLLOW` line cannot build. From 2.1 the sandbox
  image runs the classic driver as the verb `work-classic`, which pi-rukas
  has from v0.17.0: a `release:` line older than that gave the host the new
  programs with no image that could run them, and every issue started was
  parked. The update now stops before it downloads anything and names the
  line to set (#5120).
- While an update still owes the sandbox image, after a build that failed or one a person ran by hand, the dispatcher's line names the command that ends the wait, `tehas update --pending`, and `state/starts.json` gives each issue it held the reason `update-pending`, which `tehas order --json` shows (tehas-app/tehas-factory#5125).
- On a host whose instance names no adapter upstream, the fetch-only
  timer of the plugin units now stays off. It woke every 15 minutes and
  found nothing to do: the fetch reads the signed list from the upstream
  alone. `bootstrap.sh plugins` enables that timer only where an upstream
  is named, a run that names none takes out one an earlier run left
  standing, and the run that names an upstream enables it again with no
  other step. (#5282)
- The first update from 2.0 to 2.1 now also stops on a `PI_RUKAS_FOLLOW`
  line that the 2.1 sandbox image cannot run. That update is run by the
  2.0 console, which has no check of its own on the line (#5120), so it
  went on to switch, and the host had the new programs with no image that
  could run them. The settings check that every update asks of the release
  it is about to run, before it switches, now refuses a `release:` line
  older than 0.17 and names the line to set, so the release refuses the
  line itself, whichever console runs the update (#5292).
- `scripts/verify.sh --changed` no longer leaves a process of a failed step
  running after the gate. When the workspace's tests passed first and the
  shell tests failed after them, a child of the shell tests that had lost
  its parent kept running, and the gate's own tests then failed on it. Once
  both long steps are done, the gate now ends every process group of theirs
  that still holds a process, whichever step finished first.

### Adopter action

If an update stops with `rukas:`, or with `PI_RUKAS_FOLLOW=release:0.16
follows a line whose newest release is older`, set
`PI_RUKAS_FOLLOW=release:0.17` in `instance.env`, or drop the line to follow
the pin the release ships with.

## v2.1.0 (2026-12-15)

tehas 2.1 lets a program follow a factory as closely as a person can, ships as one signed tarball, and starts its agents faster. GitHub works as in 2.0: every factory keeps the GitHub code built into tehas.

### Changes

What 2.1 changes from 2.0.x:

- `tehas status --json` answers everything the front page shows, `tehas console <issue> --after <next> --json` follows a cycle from its start with each line once, and `tehas epics` and `tehas preview --json` print the open epics and the previews (tehas-app/tehas-factory#3897).
- The harness has its own name in the answers: `versions.harness` and `checks.harness` take the place of `versions.rukas` and `checks.rukas` (tehas-app/tehas-factory#4241).
- A release is one tarball for each architecture with its checksum and its signature. The installer, the front, the plugin lists and the engine are inside it and are no longer downloads of their own.
- A first install is one command. It checks the checksum and the signature of the release before it runs anything from it ([Start](/start)).
- The agents of a cycle load from prebuilt bundles and start in about a second, where they took about 14 (tehas-app/tehas-factory#4245).
- tehas follows the 1.0 line of pi-rukas. The classic driver stays the default (tehas-app/tehas-factory#4445).
- `tehas dispatch --once` runs one poll and ends (tehas-app/tehas-factory#4441).
- While an update still has to build the sandbox image, no cycle starts. The starts go on by themselves after the build (tehas-app/tehas-factory#5115).
- A comment that says why an approval was refused is written once, not on every poll (tehas-app/tehas-factory#4022).
- The front page is at `/` alone. `/floor` is gone.
- A release carries the GitHub plugin v1.0.0 and checks its package. No factory runs on it yet (see Known issues).
- The pinned tools moved, Node 26, Pi 1.10, Playwright 1.66 and Rust 1.100 among them. `host/versions.env` has them all.

### Known issues

- A factory that names an adapter upstream finds no work. That path is still being built, and a factory that has to work names no upstream (tehas-app/tehas-factory#5102, tehas-app/tehas-factory#5103, tehas-app/tehas-factory#5104).
- No plugin runs its own code on a host: no release carries the program that does it. With the `plugins` switch on, a pinned plugin whose manifest names a start hook holds every start. Leave it unpinned, name it in `TEHAS_PLUGINS_OFF`, or clear a start with `tehas phase lift <issue>` (tehas-app/tehas-factory#3298).
- After a sandbox image that failed to build, or one built by hand, no cycle starts until `tehas update --pending` has ended well, and the log does not name that command (tehas-app/tehas-factory#5125).
- A queue of more than 200 watched issues is cut there, with a warning (tehas-app/tehas-factory#3912).

### Still being built

- The plugin line, the remote runner, work orders and adapter egress are in the code and off. A setting or a command of the last three stops with 78 and says so.

### Adopter action

Before the update:

- Take a `TEHAS_ADAPTER` line out of `instance.env`, whatever its value, `off` and `0` too. 2.0 took those two, 2.1 refuses them.
- If `instance.env` sets its own `PI_RUKAS_FOLLOW` to a line before 0.17, set it to `release:1.0` or take the line out. An older pi-rukas does not know the classic driver by the name 2.1 asks for, and every cycle of it is refused with 78.
- On a host that industry runs, use industry v2.1.0 or newer, never v2.1.0-rc.1: that one takes the App key of a factory away (tehas-app/tehas-industry#2834).

- Only on a host that runs a candidate from v2.1.0-beta.7 to v2.1.0-rc.3 with `TEHAS_PLUGIN=on`: set it to `off` in `instance.env`, update, then set it to `on` again and run `tehas update` once more. The candidate refuses the plugin's package otherwise, before anything changes (tehas-app/tehas-factory#5148).

After the update:

- Run `bootstrap.sh user` as the tehas user, from the checkout the update names. The pinned tools moved and follow only then. Until it has run, `tehas update --check` says that the dependencies are not OK.
- An own `sandbox.Dockerfile` that runs `docker` installs the client itself now: the sandbox base no longer has it (tehas-app/tehas-factory#4245).
- Read `versions.harness` and `checks.harness` in a program that read `versions.rukas` or `checks.rukas`, and `harness` in the MCP answer `factory_status`.
- Take the installer, the front, the plugin lists and the engine from the tarball, under `tehas-<tag>/`, in a script that downloaded them by name.
- Point a link to `/floor` at `/`.
- Install `musl-tools` on a host that builds tehas from a checkout, or run `bootstrap.sh` there, which does it.

The candidates below and the list under "All changes of 2.1" hold every change by its number.

## All changes of 2.1

### Changes

- A release ships the adapter component of the GitHub plugin's
  `v1.0.0` in place of `v1.0.0-rc.10`.
  The path through the plugin is still off by default and still being
  built: every factory uses the GitHub code built into tehas.

### Adopter action

None.

### Changes

- `tehas update` on a host with `TEHAS_PLUGIN=on` takes the GitHub plugin's
  package again. The release's default entry named the hash of the package's
  index in place of the hash of its `dist/`, so every update with plugins on
  ended with exit 1, `the entry package ... is refused: its sha256 ... does
  not match the entry's ...`, before anything on the host changed. The release
  gate now makes the same check of the published package.

### Adopter action

Only for a host that runs v2.1.0-beta.7 to v2.1.0-rc.3 with `TEHAS_PLUGIN=on`:
the release it runs makes the check, so it refuses this update too. Set
`TEHAS_PLUGIN=off` in `instance.env`, run `tehas update`, set it to `on` again
and run `tehas update` once more. Setting it in the environment alone does
nothing. Any other host has nothing to do.

### Changes

- A start refused because a plugin's filed files changed now parks with the reason `plugin-files-changed` instead of the general reason of an exit 4, and the dispatcher's hold names it (#2751).
- The plugin gate refuses a new sign-in with "Too many sign-ins under way" when 1024 are already under way, instead of dropping the oldest. A flood of requests can no longer end a person's sign-in in progress (#2769). One sign-in gets at most 4 trips to GitHub. A flood can still hold off new sign-ins for up to 10 minutes.
- The plugins' gate reads a request body only on a press or a sign-out, and at most 16 connections read one at once, so slow request bodies can no longer hold every connection of the gate (#2770).
- The plugin gate sends the same `Permissions-Policy` on every answer: files, errors, redirects and kept files now also deny USB, payment and reading the clipboard, as pages did (#2771).
- A plugin sign-in lasts at most 12 hours from the GitHub sign-in. Signing in on another plugin name from the same sign-in no longer starts the 12 hours again (#2771).
- `tehas plugin check`, `tehas plugin review` and `tehas update` vet a plugin's `dist/` before anything runs it. Vetting is an aid to the person who approves a plugin, not the fence: the gate's content security policy on every view, the sandbox of the frame a view runs in and the grant check on every call of a run stay the boundary. It keeps only JavaScript, HTML, CSS, the modules the manifest lists and its listed library files with their sha256, under the size caps of each part, with file names of plain letters, digits and `._-/`. The plugin's own code is parsed as a module by oxc, with the early errors of strict code, and a file with any error the parser reports is refused; in what it parses, vetting refuses a line over 1,000 characters, `eval`, `Function` and `constructor` as any name, property or string, a `with` statement, an `import()` of anything but a plain string, `<!--` and `-->` in code and a source map. A parse cannot see every way to run a string as code, and those are left to the checks at run time. Imports stay in the plugin (a driver's `tehas` and its own files, a view's own files, listed libraries, the kit and Solid), and a listed library's JavaScript that the plugin's code or pages reach is read for its imports as written: only listed files and Solid, never `tehas`, a `node:` module or a URL, and no `eval`, `Function` or `constructor`; a listed file nothing reaches is held to its sha256 alone. Each address is resolved by the URL standard's parser, as a browser resolves it, and one with any scheme but `data:`, a backslash or an ASCII control character is refused. A page is read by html5ever, the HTML standard's tokenizer and tree builder, as a browser builds it (`<svg>` and `<math>` included), a sheet by cssparser, the CSS standard's tokenizer, and neither loads an address of another origin, nor a file out of `dist/view/` but a listed library's, from the attributes and rules the manual lists (an SVG or MathML element's attributes that take a `url()` among them); a sheet's string a line's end cuts is refused. A page holds no script written into it, an event handler among them, and every script is a module; markup a browser reads only by recovering from an error, an HTML comment, markup in a raw text element, markup in a style tag, a `<plaintext>`, a `<base>`, SVG `<animate>` and `<set>`, `attributionsrc`, elements nested deeper than 512, an element with more than 256 attributes and a `srcdoc` nested deeper than 4 are refused, and so is a plugin whose pages build more than 65,536 elements, 262,144 attributes or 4 MiB of attribute names and values, the formatting a browser opens again for each paragraph counted; a page's tokenizer errors past the first 16 are counted in one line. One library is let through with `Function` and `constructor` by the sha256 of its file, elkjs 0.11.0's and 0.9.3's `lib/elk.bundled.js` as npm publishes them, and is still held to its imports and `eval`. Each `tehas` function the code uses is one of `tehas:plugin@2.0.0`'s, with the ask it needs, and an `import()` of `tehas` needs them all. Both answers give the sha256 of `dist/`, `review` says when it changed since the pin, and both name what they do not check yet (#3301).
- A refresh works out the policy of each page of its view once, when it swaps the view in, with the same tokenizer and tree builder, and keeps it in the view by the sha256 of the page; the gate takes the sha256 of the page it serves and looks the policy up, and reads no page on a request, which a test holds by counting reads. A refresh reads a page of at most 512 KiB, each file once and at most 16 MiB of pages in all; the gate answers 404 for a larger page, and an error page for each page past the 16 MiB, which the refresh marks by its place, unread, unless its bytes are a kept page's. Any other page with no kept policy, one written after the swap or in a view swapped in by an earlier tehas, gets the strictest policy, no inline script or style, nothing from another site and `sandbox` with no token, under which a browser runs no script and follows no meta refresh, though the policy still names the view's own style sheets, images, fonts and frames, `connect-src 'self'` and `form-action 'self'`, and a line in the gate's log. A comment inside a `textarea` or a `title`, a character reference in an attribute, or a `title`, `textarea` or `style` inside an `<svg>` or a `<math>`, no longer hides an event handler or a refresh from it, every page tehas reads that the earlier reader refused is still refused, a page with an event handler and a meta refresh gets the error page at 1 KiB, 404 at 600 KiB and the error page past the 16 MiB, a page whose elements nest deeper than 512, that builds more than 65,536 elements, 262,144 attributes or 4 MiB of attribute names and values, or that has an element with more than 256 attributes gets an error page, in the tests' release build the policies of a one-page view of 512 KiB are kept in under 1 s, a page of 8 MiB is not read, and a view of 16 MiB of the slowest pages is kept in under 60 s, each in under 256 MiB, and an inline block's hash is of its text as a browser takes the hash of it: each line end as a line feed, and inside an `<svg>` its character references decoded (#3301).
- The kit carries `<tehas-plugin-view>`, which frames a plugin's view in a sandbox that allows scripts and nothing else and gives each load of the frame a port of its own, and its Solid exports the helpers that Solid 2's compiler imports for JSX. The plugins' gate gives each page of a 2.x view an import map to the kit's Solid and serves the kit to a plugin with a 2.x view (#3305).
- The plugins' gate and `tehas plugin call --login` read a person's permission as the dispatcher does: the role first, and a custom role as `read` at most, whatever it allows. A person with a custom role that allows pushing no longer passes `TEHAS_PLUGIN_ACCESS=write` (#3307).
- `sudo ./bootstrap.sh plugins <user>`, which `bootstrap.sh root` runs too, makes the system users, the group, the directories, the units and the sudo rule that run plugins for the user's instance apart from that user, named `tehas-<role>-<id>` from a record of the instance's path in `/etc/tehas/instances`. The instance directory must be the user's own. `--move <id> <path>` records an instance directory that moved. `install.sh` restarts those units through the rule once their programs are installed (#3340).
- A 2.x plugin's skill file opens with a frontmatter: its `description` is the line a chat shows, and its `chats` say where it shows. A skill with no `chats` shows in no chat for now. `tehas plugin skills` lists a 2.x plugin's granted skills from it, and `tehas update` refuses a skill file with no frontmatter or no `description`, naming the field (#3417).
- A plugin's `origins` refused by the manifest reader now say which rule the URL breaks: not https, a port, user information, a path, a query, a fragment, an IP literal, a trailing dot, or a host that is not a lowercase A-label (#3417).
- `tehas dev <name> --disposable` starts a session in a clone made fresh at its start, at the tip it fetches then from the product's remote, and removes the clone, its state and its images when the session ends. It never takes a kept clone, also not one made while it waited for the lock, removes its clone when it is refused after making it or when its terminal closes, stores no author, exits 1 and makes nothing when that fetch fails, and exits 74 when what it leaves could not all be removed (#3425).
- `tehas dev <name> --disposable --login <login>` starts a session that acts on GitHub as a person, with the GitHub App user access token its caller keeps for the login. Once the session is open, the caller gives the token, a GitHub App user access token (`ghu_`), on standard input to `console dev token <login>`, which keeps it only while a session of the login runs, checks with one question to GitHub that it is the login's and keeps it in `~/tehas/state/github-logins/<login>`, mode 600, in one rename; the caller writes it again the same way before it expires. The session waits up to two minutes for the first token, checks it once, reads it from that directory alone, read-only, with no `GH_TOKEN`, and removes it when it ends, under a lock every write takes, so no write puts it back. The next such session and `tehasbot clean` remove what a session killed before its end left. `tehas state pack` leaves the directory out (#3426).
- A plugin manifest may ask `frame`, an outside page the admin names; a manifest that names the page itself, as `frame:<id>=<url>`, is refused with why (#3542).
- `tehas plugin check` reads a version 2 manifest's `live:`, `every:` and `clock:` asks by their grammar: `live:` names one of `status`, `running`, `analytics` and `plugins`; `every:` runs from 1m to 720h in its largest whole unit, with a 1h floor beside `model:<tokens>`; `clock:` takes `daily` or days of `mon` to `sun` and `HH:MM` times, at most 4 words and 24 times a day; and a plugin asks one schedule kind. Each refusal names the ask (#3543).
- A plugin's skill file may hold up to 8192 bytes, up from 2048, and may use `#` and `##` headings. A chat gets the skill with its headings moved down so the shallowest is `###`, at any depth of list items and blockquotes, read as CommonMark reads it. A heading underlined with `===` or `---` is still refused, in a list item or a blockquote too. A skill may hold no HTML: a `<` that a letter, `/`, `!` or `?` follows is refused anywhere in its text, code included, so a placeholder such as `<name>` is refused too; write `&lt;`, and a placeholder in braces, such as `{name}`. The same rule holds for the frontmatter's `description`. One skill refused refuses its whole plugin. Before, only a line that opened with `<!--` was refused. Two shapes that Markdown readers read differently are refused too: an empty list item that opens on a marker alone, and a `---` or `===` line right under a link reference definition (#3544).
- tehas now checks the comments of a retry against the runner's own rules
  before writing `comments.json`: items the runner would drop without a word
  are left out here, and when the approval record cannot give a
  file the runner would accept, no comments file is written at all (#3575).
- A new setting, `TEHAS_ISSUES`, names where the factory's issues come from, beside `TEHAS_CODE_HOST` and `TEHAS_TICKETS`. This release builds `github` alone, the code host's own issues, and a missing or empty setting means the same, so an instance without the line loads unchanged. Any other value stops every command with 78 (#3597).
- `tehas plugin check` reads an adapter's `adapter.realms` as a closed list: `code-host`, `issues` and `tickets`, each named once. Any other word, or a realm named twice, is refused by name (#3597).
- The host manual now says what the cycle's read of the issue's labels is, and what the cycle says when the labels cannot be asked for or the answer cannot be read. The work manual's wording about the read's second question is tightened (#3816).
- A poll that reads no issue's history of its own, an idle poll among them, asks the repository's labels once, not twice: the credit judge asked them again although it had read no issue's history since the queue's read, where its answer could only repeat it. A poll that does read a history still asks again, after those reads, as before (#3821).
- The analytics program no longer lets a queue of programs open the
  database one after another run into a ten second timeout on a slow
  machine. The wait on the database's turn now bounds one program's
  step at a time: a holder at work stamps its lock file at each step,
  and the openers behind it keep their place in the queue while it
  works. A holder that hangs, moving neither the file nor its word in
  the lock file for the whole wait, is answered as before, with an
  error that leaves the file as it is (#3838).
- The pi lockfile names the license of every package again: minimatch,
  ws and @isaacs/nonrecursive-glob-match had lost theirs. No package or
  version moves, but the lockfile's pin in `host/versions.env` moves with
  the file, and a test now fails, naming the packages, when an entry of
  the tree names no license (#3884).
- The manual now says what is true for 2.x: the dashboard and the host
  bridge (`/host/bridge.json`) are legacy, take no new features, and their
  removal is planned for 3.0. The surfaces stay as they are through 2.x and
  no name is removed (#3896).
- `tehas console <issue> [--json]` prints the tail of one issue's console
  file, the same tail `tehas top` shows on the screen: the last 200
  non-empty lines, each masked as a log is, read from the live tree with
  no instance settings (#3897).
- `tehas status --json` now answers everything the front page draws of the
  queue: the four issue lists (`queued`, `awaiting`, `stopped`,
  `completed`) with their `links` and the `noResources` word, read from
  the queue's own file beside the health file. `versions` also carries the
  managing program (`manager`, with its `name` and `version`) and the name
  of the image the sandbox runs (`rukas.image`) (#3897).
- `tehas status --json` says more about each cycle: the running rows and the
  new `last` row (the factory's last start, in the same shape as a running
  cycle) carry `status` and its line `statusText`, the file of the cycle's
  `console` by name, `updatedAt` and `attempt` where the view holds them. On
  a read-only instance `starts` sits beside `readOnly` with what each start
  left, the `change` its cycle would have opened among it (#3897).
- The queue's reads say when they are too big to be the whole answer: more than two hundred watched open issues is a cut read, named with a WARN, and the lists of work keep the file of the run before instead of quietly holding only the newest two hundred. On a day with more closed issues than the thousand the events' window holds, the read narrows to the watched marks and still names the closed events those marks hold; a cut or refused page never leaves a short list kept as the whole (#3912).
- When another program holds the analytics database too long, the open's
  error now says it waited about its bound, since a last try can overshoot,
  instead of a rounded whole number of seconds. (#3921)
- tehas now also leaves out a comment item whose file path holds format
  characters (bidi marks, zero-width spaces), so such an item is not
  written only for the runner's text to carry it (#3929).
- An operator's `tehas pause` taken while the update's carry holds the host after a failed read of the old control issue is no longer lost when the carry reads again: the hold owns its flag, a clean re-read takes off only a hold the update still owns, and a pause taken over the hold writes a flag of the operator's own (#3931).
- A plugin manifest that gives its `timeout` (or `driver`) a value it
  refuses, such as `null`, now gets one refusal instead of two: the
  value's own rule, and no longer a second reason calling the field
  missing when it is present. A field that is truly absent is still
  refused as missing, with the same words (#3992).
- `tehas top` and `tehas console` now read only the end of a console file
  before keeping their last 200 lines, so a huge one no longer costs the
  whole read; the answer is the same lines, each still masked whole (#4004).
- The console section of `tehas top` now masks its lines as the console
  verb does: a secret in the shown tail no longer prints in the clear
  (#4014).
- The console tail mutes a PEM private key that crosses lines: `tehas console`
  and the MCP's `factory_console` no longer print a key's body lines or an
  orphan footer, even when the kept window starts inside the key. The rule
  covers keys whose footer ends in `PRIVATE KEY` (#4019).
- A key the write-time mask saw whole inside one entry is stored as header
  and stars, the same shape a header-only entry has, so it opens a block and
  mutes the rest of the window: the mask cannot tell the two apart, and the
  extra muting is the safe direction (#4019).
- The credit judge checks each granting label's pin against the ids the board read saw for the labels an issue carries, not only against the repository's label list and the label events. A label deleted, recreated and re-pinned while a poll was reading it no longer credits a start: the issue waits for the next poll, which sees the new label everywhere.
- A poll with `TEHAS_COMMENT_APPROVAL=on` says the reply to a refused
  approval comment once for the issue and the refusal: the same reply is
  not posted on every poll while the refusal stands, and a new reply is
  said when the refusal changes. A dry run says the reply in its log and
  writes nothing to GitHub (#4022).
- Reading the epics pages now refuses a malformed field: a field of a wrong type stops the run instead of building the document with an empty word or a zero where the answer said something else. A field that is absent or null reads as no value, as before, and a number written as a string is read (#4027).
- The MCP log answer masks its lines as one whole, so a private key that
  takes several lines is hidden even when the answer stops in the middle
  of it. A multi-line key read back from a session's log printed its body
  lines in the clear before (#4031).
- A pull request whose count of comments, files or review comments on
  GitHub disagrees with its list is now read as the list holds it. The
  pull request read took those counters as the lengths of its lists and
  failed such a read as inconsistent on every read, so a drifted counter
  held the pull request on every poll. The read now follows the pages
  until one is not full, and the list wins over the counter (#4032).
- A pull request whose list of files reaches GitHub's most of 3000 is
  now read as cut rather than as whole: GitHub lists no more than that,
  so a list that fills up to it on a full page cannot be known to be
  complete (#4032).
- A bot-login file the reader cannot read no longer answers as no bot. The
  poll, the checks and the adapter now say it cannot be read and stop,
  instead of quietly skipping the guard that keeps a bot's id from being
  read under a bare slug that may be another account's (#4033).
- When a cycle opens an issue and the site's answer is lost, an empty title search no longer settles the open as not made: the cycle says it may have created the issue and to list before creating it again, as it does when the read fails outright (#4034).
- `tehas github-token` says the token could not list its repositories when GitHub answers with a body it cannot read, or when the installation passes 10,000 repositories, instead of saying the installation does not reach the repository (#4034).
- A state import that fails and cannot move a token directory back keeps the staging directory and names the token in the failure, rather than dropping the word (#4034).
- A cycle whose private-name mask cannot be built stops at once with exit 78 and the reason, instead of running with no mask (#4034).
- The poll warns when the refresh request directory cannot be listed, instead of deciding as though no request waited (#4034).
- The public surface list and the manual now name the five MCP tools the
  server already served to a full key: `factory_ticket`,
  `factory_tickets`, `factory_git_log`, `factory_git_show` and
  `factory_git_blame`. Their arguments are listed; they carry no output
  schema, written down as a departure. (#4035)
- `tehas api --json` now gives null for an empty version part, as
  host/docs/api.md already says it does: for install text like `v1.2.3+`
  or `+abc`, the missing release or commit is null, not an empty
  string. (#4035)
- `running[].since` is null when the start cannot be read (the schema
  now says so). `tehas status --json` printed null when a health file
  held no start or a null one; a word or a number in its place was
  copied through, which the status schema itself forbade. It now prints
  null there too, and the schema types the field a date-time string or
  null. The field stays required and a running cycle never disappears;
  `last.since`, in the same row shape, says null the same way (#4035).
- The poll reads an item's comments once. Where an issue and its blueprint
  are one item, the blueprint answers the comments and the ticket is not
  asked, so an issue with no comments pays no second read. Past a hundred
  comments the one whole read is cut and the newest hundred are asked of
  the ticket's own tail, as the old read asked them. A site whose ticket
  refuses notes as unsupported is answered from the blueprint there too:
  it answers now, where that read used to fail (#4036).
- An issue whose page timeline was cut pays one whole-history read per poll,
  not two: the same read of the tickets port answers the page's events and
  the credit judge, and it is bounded by the port's own cap (#4036).
- A malformed TEHAS_CAPS_WAIT now refuses with 78, naming the shape it
  accepts, instead of each command reading the same value differently
  (#4038).
- The mask now closes a private key block only at a footer whose type words are the header's own. A key that meets a footer of another type, for example a BEGIN EC header with an END RSA footer, stays hidden behind the stars to the end of its entry or window, so nothing that stands after such a footer is answered in the clear (#4056).
- `tehas status --json` no longer copies fields that could not fit its contract: a running cycle or the last start whose number is not a whole number of at least one is left out, and an attempt, a status word or a console name that is not what the contract allows is left out beside it (#4080).
- The `starts` table of a read-only instance now follows the same record as `readOnly` itself, so the two fields appear together, and a queue file that is missing or malformed lists no starts (#4080).
- The contract of `tehas status --json` says plainly what the object already did: the last start is an object and never null, and the body of a read-only start's change is at most four thousand characters (#4080).
- `factory_search` no longer answers the lines of a private key that spans
  several lines: the lines of a log are masked as one whole as the search
  reads them, as `factory_log` masks them, and a key still open where the
  byte cap falls is muted. (#4093)
- tehas state unpack puts this host's token back when moving a later token fails (#4102).
- The key mask now knows an armored PGP private key: a `-----BEGIN PGP PRIVATE KEY BLOCK-----` block is hidden in the logs, the search and the events answer like any other private key block, the old armor that says `SECRET KEY BLOCK` as well, and a public block stays in plain text (#4111).
- A queue answer that carries the board's marks list with no entries is now refused as malformed on the approval path: no approval credit stands on the pins and the label reads alone when the board named none of the marks of an issue the reads show carrying them (#4112).
- A gh call whose output or input holder escaped the process group answers a failed read after the grace instead of waiting forever (#4134).
- When a state import fails and cannot put the host's own tokens back,
  the failure names the exact path each token stands at, so no one has
  to search the staging tree for a token. The scratch that holds left
  tokens is kept, as before. (#4137)
- A version 2 plugin manifest may name the plugin's own `version` (`<major>.<minor>.<patch>`, its release tag without the `v`), what it `requires` (`tehas`, `industry` and `obeya`, each at a `<major>.<minor>`), and where its views sit in industry's navigation: a view's `area` (`top` or `bottom`), `group` and `order`, with the plugin's own `groups`, two levels at most. Each is optional. `tehas plugin check` refuses a `requires` it cannot read or that names a part tehas does not know, and a group a view or a group names that the manifest does not define (#4145).
- A plugin's skill may no longer hold a link reference definition. A definition renders as nothing, so its label, its address and its title were text a model read and a person never saw. A skill that needs a link writes it out, such as `[text](address)`, and a skill that holds a definition is refused (#4216).
- The shim counts what the host copies of a `cite` or a `link` answer, as it counts every other read: past the budget the name or the link is refused, and the cut is counted in the handle's reports.
- The doc of the answer budget holds each item to the bound strictly and names the one moment past it: growing the last string may hold its old and its new buffer together, measured at up to 1.22 times the host's hold, still under a run's memory cap.
- The repository now follows tehas-standard v3. How it is kept moved to
  `.tehas/tehas.toml` and `.tehas/architecture.toml`, the check
  definitions moved into the standard's check libraries, and this
  repository keeps only the scopes and the counts (#4239).
- The architecture test holds the v3 front-end checks now: the kit
  checks, the escape-hatch ratchets for Rust, Python, shell and the
  shipped JavaScript, and the pure-model check. `raw-statuses` is read
  by the standard's own pattern, which measures 158 where the
  repository's private one measured 178; the twenty wider clauses that
  private pattern had added keep counting as a repository check of its
  own, `status-forms`, at its measured 20.
- A cycle starts each pi child with pi-rukas already compiled: the sandbox image ships pi-rukas's jiti compile cache, so a pi start takes about 1.4 s instead of 14 s (#4245).
- The sandbox base no longer installs `docker.io`. A cycle is never given a Docker socket, so the client had nothing to talk to (#4245).
- A failed pi-rukas `install.sh` now fails the sandbox base build instead of passing silently (#4245).
- `tehas epics` prints the repository's open epics, the open issues labelled epic that hold no sub-issue, and `tehas epics --json` prints them as one document, the same the dashboard's epics panel reads from `live/epics.json` (#3897).
- `tehas preview --json` prints the previews of the open pull requests and
  of the default branch, as the previews last listed them (#3897).
- The plugin manifest reader reads the 2.2 table, and `api/plugin-manifest.schema.json` is the schema of `tehas-plugin.json`. A manifest for a major this tehas does not read is refused with its reason, and `tehas plugin check` exits 3, as it does for any rule the manifest breaks; a refused manifest is never a settings failure.
- `tehas plugin` says a 2.x plugin's views by their ids, and a 2.x manifest is read without a build, so an update fetches, reads and marks it ready without touching docker.
- A cycle's pi children load pi-rukas from its prebuilt JavaScript bundles instead of the shipped jiti compile cache: about 0.8 s per child instead of about 1.4 s. The sandbox image sets `PI_ENSEMBLE_CHILD_EXTENSION_LOAD=aot`, and its build fails if the bundles are missing (#4245).
- tehas follows the 0.16 line of pi-rukas, whose `install.sh` registers the extension at those bundles (trail-openers/pi-rukas#2829).
- `tehas plugin check`, `tehas plugin review` and `tehas update` keep an adapter's route table at `dist/routes.json`, the one file of `dist/` that is neither code, a page nor a module, and read it as `api/adapter-routes.schema.json` describes it, every object closed. The plugin renders the table, and tehas reads it only from the released package, by its vetted hash. A plugin that is not an adapter, or a route table at any other path, is refused (#3301).
- Plugins, still being built: the 1.x plugin image build and run path are gone. `tehas update` builds no plugin image; `tehas plugin run`, `hook`, `log` and `call`, `tehasbot plugin` and the runner's units are gone; a line of `TEHAS_PLUGIN_LIMITS` or `TEHAS_PLUGIN_MODEL_DAY` is dropped with a warning (#3312).
- `<tehas-plugin-view>` carries a plugin view's channel on each load's port: the view sends `ready` and `press`, the element sends `output`, `answer` and `error`, each by its schema in `api/plugin-view-*.schema.json`. A view's message is at most 64 KiB, 20 a second and 2,000 a load, with one press in flight; one past a limit, malformed or of a type the element does not take is dropped and the view is told why by code. A press uses the single use nonce the element issued last on that load, and its answer goes to that load alone. An action that acts as the person runs only after a confirm the element draws in its own page, naming the action's label, and a draft a pressed run left is filed only after a confirm that shows its exact title and body. No message of a view confirms, and no text of a view enters the page (#3343).
- A skill's `description` that YAML reads as a date or a number, such as `2026-11-30`, `1:30` or `+.inf`, must be quoted, as a null, a bool or a number already must, so the line a chat shows is the line GitHub's frontmatter table shows (#3591).
- A plugin's `clock:` ask may name up to 24 times in one word; it was refused past 64 characters, about 10 times. A word of more than 24 times is refused by its own rule. The check of an admin's outside page (`frame:<id>=<url>`, not served yet) refuses an IPv6 address written without brackets as a literal IP, a URL holding a quote, a backtick, `<` or `>`, and every page while `TEHAS_DOMAIN` is empty; it compares a domain with a trailing dot as the same name, and writes the page's origin as a browser does, the port as its number and none for 443 (#3599).
- `tehas status --json` says when the queue's own file was last written, `queueTime`, which the dashboard shows as when the queue was read, and gives each running cycle and the last one the `title` of its issue, as the dashboard shows it beside the console (#3897).
- `tehas console <issue> --json` gives `next`, where to read on from, and `tehas console <issue> --after <next> --json` gives the whole lines that came after it, each once, so a program follows a cycle's console from its start as the dashboard does instead of seeing only its last 200 lines. `next` names the cycle's attempt too, so a place kept from an earlier cycle of the issue starts the new cycle's file over with `continued` false (#3897).
- The runner commands of 2.1 have their shapes, under the feature `remote-runner`, still being built: `tehas remote offers`, `take`, `download`, `token`, `check-in`, `result` and `stopped` in `api/commands.txt`, the objects they print and read in `api/remote-*.schema.json` with samples and their types in the ports, the settings `TEHAS_REMOTE_RUNNER`, `TEHAS_PLACEMENT`, `TEHAS_REMOTE_ROOM`, `TEHAS_LOCAL_SLOTS` and `TEHAS_REMOTE_CHECKIN_S`, and `"remote-runner": false` in the `flags` of `tehas api --json`. Every subcommand exits 78, and a line of one of the settings stops every command with 78; nothing offers, takes or runs an attempt yet (#4210).
- Vetting reads each JavaScript file of a plugin's `dist/view/` as a classic script too, where it parses as one, since a view's module can load any of them with a `<script src>`: a `/` after `await` divides in a script and starts a pattern in a module, so code that one read takes for a pattern is refused if the other finds `eval`, `Function` or a computed `import()` in it. The gate places the kit's import map in a page with the same HTML tokenizer that reads the page for its policy, so text before a `<head>` tag no longer moves the map after it (#4212).
- `tehas status --json` names the program the cycles run in as `versions.harness`, with its `name` (`pi-rukas` today), `version`, `commit`, the `image` the sandbox runs, `latest` and `behind`, each `null` when it cannot be read and never left out. It replaces `versions.rukas`, which is gone. The health file says the same as `checks.harness`, with what is pi-rukas's own (what the host follows, the commit it names, the clone's commit and the instance layer) under `checks.harness.detail`, in place of `checks.rukas`. The MCP `factory_status` answers `harness` with the six values in place of `rukas`, and the footer of the front page names the harness by its own name (#4241).
- Work orders have their shape (#4290): the feature `work-orders` is
  registered as still being built, so `TEHAS_WORK_ORDERS=on` stops every
  command with 78 and `tehas api --json` lists `"work-orders": false` in
  `flags`. An optional `workOrder`, the canonical lowercase text of a
  version 7 UUID by the new `api/work-order.schema.json`, is named in the
  payloads of `cycle.started`, `cycle.ended`, `cycle.parked`,
  `question.asked`, `change.offered`, `change.merged` and the gate before
  `cycle.started`, each with a new `.wo.json` sample, in `running` and
  `last` of `tehas status --json`, in the lines of `tehas history --json`
  and `tehas export --json`, and in the answers of `factory_status`,
  `factory_issue`, `factory_sessions`, `factory_session` and
  `factory_events`. Nothing fills it yet, and none of it is on the
  surface list until the feature ships.
- A release carries the GitHub adapter plugin (tehas-app/tehas-plugin-github), and its release gate checks that the plugin's component fits the adapter world of that release. The plugin serves a factory only where its instance names an adapter upstream, a path that is still being built and does no work yet. Every other factory keeps the built in GitHub code as its code host, issues and tickets supplier, as in 2.0.
- `/floor` is no longer served. Since 2.0 it only sent a reader to `/` with a permanent redirect; the factory floor it named left core in 2.0.
- From 2.1 the repository follows tehas-standard std4, the line, not a
  pinned stamp. The architecture test takes the check library from the
  line's latest stamp at each run: it fetches the public standard once
  per run and keeps the last resolution in a cache, where the pinned run
  needed no network. `.tehas/checks/rust.toml` and the stamp pin are
  gone, and every count holds where it stood. The five page models of
  `host/fun/factory` have property tests, each with its larger number
  written beside it (#4356). What std4 adds that is not met yet is
  written as a departure in `docs/architecture.md`, each with the issue
  that meets it: the property tests at their larger number in the
  release gate of a release candidate (#4357), the proofs run last and
  no option of the tag task skips them (#4358), and Kani proofs for the
  decisions with weight (#4359). The review questions take std4's two new ones.
- `tehas plugin check` and `tehas plugin review` now stand each answer beside what it did not check: that the engine parses each JavaScript file, that each WebAssembly module keeps its audit of part 1.1, that each vendor library holds the bytes its upstream holds, and that the plugin's tests pass, each with the command that checks it. The operator reads the modules and says which its engine could not parse, and a check or a review that gets no answer says so rather than keeping the file (#3301).
- `tehas plugin review` now holds each vendor library to its upstream: it fetches each file the manifest lists, with no credentials, from the single address its `npm:` or `git:` form builds, and refuses the plugin when the bytes are not the ones the manifest's vendor names (#3301).
- Plugins are managed on the host, with the settings they need:
  `TEHAS_PLUGINS_MAX` bounds how many plugins `TEHAS_PLUGINS` may name
  (default 42, where it was a hard 4), and `TEHAS_PLUGINS_OFF` names the
  plugins the host keeps and does not build or serve. A plugin of that
  list keeps its files and its state and lends nothing, to the gate or to
  a chat's skills. Each plugin now also carries its own `enablement.json`
  beside the fetch's `state.json`: only a record that reads as enabled
  serves the plugin, so a record of off, a file dropped to nothing
  readable, and no file at all each hold it (#3313).
- The adapter host exists: `tehas-adapter`, the program of 10.5, runs the
  adapter's world over its wasm instance and serves the five caller
  sockets, checking each peer before it reads a frame. Nothing uses it
  yet: the units of 10.5 skip it until it is installed, and it reaches a
  host when the adapter ships (#3339).

- Every call the adapter host enters is bounded: a component that loops
  is cut at the bound of its call (the bound of the poll that caused it,
  at most), whichever entry let it run, and a late call says whether the
  gate had already sent its request, so a caller never retries a call
  that may have sent one. The instance's memories are bounded together,
  not one by one. A code host remote is read only when its URL is a plain
  `https://host/path`, `ssh://user@host/path` or `user@host:path` that
  names a host the site names: any other form, a percent escape or a
  second `@` among them, is refused with nothing sent. A remote on a port
  other than the default is not supported: it is refused, and the adapter
  host says so on its error output.
- An adapter's route table, `api/adapter-routes.schema.json`, gains a graphql route's `type`, `query` or `mutation`, and `methods`, each port method's credential kind, its most writes, the route operations it may send and for a write method its typed intent, each field by its name with its type; a route's operation may be a GraphQL document's own name; a variable's `ty` gains `bool`, `id`, `list(ty)` and a `?` for a value that may be null, and its `source` gains `intent`, a field of the call's typed intent. `tehas plugin check`, `tehas plugin review` and `tehas update` keep an adapter's persisted GraphQL operations at `dist/operations.json`, read as the new `api/adapter-operations.schema.json` describes them, every object closed, and refuse them at any other path or from a plugin that is not an adapter (#3341).
- `tehas plugin --json` shows, beside each plugin's commit and state, `package_sha256`, the sha256 of the checksum file `tehas-package.sha256` an adapter's package carries of its own and the value a release pins, and `vetted_serial`, the serial of the vetted list the host accepted. Both are null while the factory reads no release package and has accepted no vetted list (#3345).
- `tehas setup` records the repository's id in the state store; a run
  again keeps an id that stands. The adapter's writes are now checked
  against the id on record before anything is sent: the writes of a
  site's ticket, blueprint and code host handles, the remote the code
  host gives for a push, the console's ticket writes, and the writes and
  the push remote a program makes through the adapter host. A name that
  has moved to another repository writes nothing; a write whose check
  GitHub cannot answer is refused too, and so is every write while the
  state store cannot say what the id on record is, so the check fails
  closed on its own read as it does on GitHub's. The tidy's own label
  edits are not held to the id yet. An instance set up before this
  release has no id on record, so its writes go by unpinned until an
  operator runs `tehas setup` again (#3437).
- `tehas update` holds what a version 2 plugin `requires` of `tehas` to the release the home runs, as `docs/version.txt` names it: a need `<major>.<minor>` is met by the same major at that minor or a later one, a pre-release included. An unmet need, or a home that names no release, leaves the plugin refused with the reason said. The `industry` and `obeya` needs stay industry's to check (#4145).
- The plugins menu lists a ready plugin granted `menu` or the bare v1
  word `view`: `tehas update` writes a plugin into `live/plugins.json`
  when the plugin is ready and granted `menu` or `view`. A plugin
  granted only v1's `view` is listed with that view, in place of a
  panel, as 2.0 promised. A `view:<id>` is listed only when the plugin
  is granted `menu`: granted without it, the view is still served
  behind the sign-in but stays out of the menu (#4429).
- A plugin named on `TEHAS_PLUGINS_OFF` now says so where a person reads:
  `tehas plugin` lists it as `off` with the reason its enablement record
  keeps, or the words that the setting is not applied until `tehas update`
  when the record still reads as enabled, instead of `ready` from the
  state the last update left, and
  `tehas update` prints one line per off plugin, `plugin <name>: off:
  <reason>`, instead of nothing at all. The off line is no refusal: the
  update is not held by a plugin kept off on purpose (#4438).
- The plugins' gate can read its ports from the operator's adapter: with
  TEHAS_ADAPTER on (the adapter is still being built, and a release refuses
  the setting), the gate asks its access questions over its own caller
  socket instead of running them through the instance's gh shim, keeps the
  sign-in's code exchange as its own over the App's client, and an adapter
  that is down or broken stops the gate with 78 before it listens (#4440).
- tehas now follows pi-rukas's 1.0 line (`PI_RUKAS_FOLLOW=release:1.0` in `versions.env`): an install from a checkout takes every 1.0.Z, and a 1.1 waits for a tehas change (#4445).
- The classic driver runs as `pi-rukas-headless work-classic`. From pi-rukas 0.17 on, the bare `work` verb is the lean engine. The capabilities check before a cycle, the sandbox build's check of its base and the build's smoke run all ask for `work-classic`. Classic stays the default driver, and lean still runs as `work-lean` (#4445).
- The plugin world's `budget` and `timeout` errors now say which one a
  host call gets when the call's deadline is the run's remaining time:
  the run's time answers `timeout`, whether it ran out during the call
  or before it started, and `budget` names only the read, token and
  module budgets a run can spend (#3297).
- The plugin engine now answers the parse the vetting of a `dist/` asks
  for: the engine component exports `tehas:engine/parse`, which reads one
  file's JavaScript and answers the imports its source names, or names the
  dynamic `import` it cannot name with its position, or answers its syntax
  error with its position, running none of the source. A parse refuses
  once any script has been loaded on the engine, so the operator
  instantiates a fresh engine per vetting. The engine is built for the
  `engine` world of `api/engine/`, which keeps what the plugin world gives
  a plugin and adds this parse; a plugin cannot call it. `cargo xtask
  engine-check` requires the export and its shape, so an engine whose
  parse is missing or built differently is never published (#3301).
- Each release now publishes two files beside the archives and their
  signatures: `plugins-default`, the release's default vetted entries
  (`api/plugins-default`), and `plugins-blessed`, its blessed list of
  immutable repository ids (`api/plugins-blessed`), each with a `.minisig`
  signed with the release key. A chain run of another repository can read
  the adapter's default entry and the blessed list from a release alone.
  The tag step now refuses a head that does not carry both files, or
  carries one that does not parse, so no release is made without both
  (tehas-app/tehas-factory#3345).
- The adapter world's docs say what a component answers, not what the
  Rust ports provide (#4378, #4382).
- The second weighing of needs now holds a plugin the host keeps off by its
  enablement record, weighed off, instead of leaving it out of the weighing.
  Where needs are read, a dependant of such a plugin is refused as off:
  "needs `x`, which is off", not as missing: "needs `x`, which is not in
  TEHAS_PLUGINS". A manifest read today refuses the needs key, so no host
  reaches that wording through `tehas update` yet; the change is the
  groundwork its next reader will use, proved by a test that puts the need
  on the weighing by hand. The resolver alone words the refusal (#4439).
- The cycle supervisor can read its ports from the operator's adapter:
  with TEHAS_ADAPTER on (the adapter is still being built, and a release
  refuses the setting), its work, cycle, report and finish verbs take their
  handles over the cycle caller's own socket instead of building a GitHub
  site of their own, and an adapter that is down or broken stops the
  command with 78 before any write (#4440).
- The dispatcher can read its ports from the operator's adapter: with
  TEHAS_ADAPTER on (the adapter is still being built, and a release refuses
  the setting), the poll takes its handles, its board and its mark word map
  over its own caller socket instead of building a GitHub site of its own,
  and an adapter that is down or broken stops the poll with 78 before its
  lock and before any write (#4440).
- The MCP server can read its ports from the operator's adapter: with
  TEHAS_ADAPTER on (the adapter is still being built, and a release refuses
  the setting), the server takes the links of a repository over its own
  caller socket instead of building a GitHub site of its own, and an adapter
  that is down or broken stops the server with 78 before it listens
  (#4440).
- Only the accept rule merges a verified list into the accepted record, and a stored record is read only inside the vetted module, where an unknown or a missing key makes it corrupt (#4467).
- A plugin's `requires` no longer names one annex: the parts are `tehas`,
  `industry` and any annex by its name, held to the plugin standard's
  annex name grammar. The word `annex` is reserved and names no part
  (#4479).
- A skill's `chats` may name an annex's chat by the annex's name, and
  `tehas plugin skills --chat` takes an annex name the same way (#4479).
- The vetted module answers whether a plugin's repository is blessed
  through one source, the reader of the release's blessed list of
  immutable repository ids. A vetted entry's blessed mark counts only
  for a repository that list names by its immutable id; an absent or
  empty list blesses nobody, and a list with a malformed line is
  refused whole, blessing nobody. The plugin gate calls it when the
  plugin switch opens (tehas-app/tehas-factory#4497) (#4479).
- The contract now states the embedded annex plugin, the plugin an annex
  carries in its own `plugin/` folder, signed and installed with the
  annex and blessed with it: the operator spec says so, the manifest
  schema gains the fields the annex's release workflow writes
  (`requires.annex`, `repo_id` and `commit`), and the manifest reader
  reads those fields only under the annex, refusing a manifest that names
  them outside one. A manifest under an annex must carry the claim: the
  read there refuses a manifest with no `requires.annex`, a claim value or
  a given release that is not `<major>.<minor>`, and a fixed part named as
  the annex. They are a claim: a plugin's standing comes from what the
  industry vouches for, never from its own manifest (#4479).
- The `requires` object of a manifest is bounded by a count again: at
  most four keys, the parts it needs, one need of an annex by name, and
  the annex claim (#4495).
- The skills command says in its own help which chats `--chat` accepts:
  the wizard, the assistant, the plugin chat, or an annex by its name, on
  the plugin standard's grammar (#4495).
- The manual no longer says an unknown chat refuses a skill: a chat name
  is refused only when it is off that grammar, and a name on it is
  accepted for an annex the host does not have, which industry answers
  (#4495).
- An embedded UI plugin's view may call its own annex through the host.
  The view sends `request` and `subscribe` on its port, and the host
  relays them to that plugin's own annex alone, answering with `response`,
  one `event` per stream event and one `end` when a stream stops. A path
  is relative to the annex's own API, the view never holds the annex key
  or the person's credential, and no message names another site. This
  release's element answers these calls `unknown` until the relay ships
  (#4485).
- A release carries the adapter host, `libexec/tehas-adapter`, and its
  component, `libexec/adapter/adapter.wasm`. The component is the one the
  github plugin released, never built by the factory: its tag and hashes
  are pinned in `api/adapter/component.pin`, and the pack refuses a
  component whose hash is not the pin's or that is not of the adapter's
  world. `install.sh` installs both only while the adapter feature is on,
  which a release still refuses.
- The sandbox build reads the smoke run of an image built from pi-rukas
  1.0. Its `work-classic` writes each event inside a `log` line, so the
  build stopped with `failed its smoke run (silent)`. The smoke run now
  stops at the first `step-started` line in either form, and a cycle's
  log reads the steps, the branch and the progress a 1.0 runner writes
  inside log lines.
- The adapter host can take the factory's token from a caller with each
  port call, as a handle with its expiry, and uses it only while that
  call runs. With less than nine minutes left it asks the same caller
  for a new one, inside the call, on that caller's socket alone, and no
  longer than the request has left. When the call ends the host stops
  using the token, and a later call cannot use it. Until a token expires
  the host still remembers its secret, only to refuse an answer that
  carries it. It remembers at most 64 of one caller's connection at a
  time: with that many still valid it lends a call no token until one of
  them expires. A caller that lends no token, or refuses the renewal, gets
  its requests refused with nothing sent. The plugin gate lends a token
  minted for the adapter's reads alone: the instance's repository, its
  contents, issues and pull requests read. It is held in memory and
  minted again once it has less than ten minutes left. After a mint
  fails and no fresh token is kept, the plugin gate lends none for a
  minute, and its requests that need the factory's token are refused in
  that minute. The dispatcher, the cycle supervisor and the MCP server
  lend none yet, so their requests that need the factory's token are
  refused (#3338).
- The adapter host's request gate now starts each call with the call's
  own deadline. A call started with one second or less left sends
  nothing and answers a timeout, and a call that pages past that point
  sends nothing more (#4493).
- An adapter plugin now gives no GraphQL variable: its `http.request`
  body names the persisted operation and gives `variables` as an empty
  object, and a body that leaves `variables` out or puts anything in it
  is refused before anything is sent. The host fills every variable of
  the operation, the repository from the instance and the others from
  the port call's own arguments, each checked against its type first.
  A search is held to the instance's repository, and an adapter host
  that knows no repository starts no call that can search. The body an
  adapter sends there is at most 256 bytes (#3338).
- An adapter plugin sends GraphQL only by a persisted operation's name: its `http.request` body names an operation of the port call in flight, and the host sends the text it holds with the repository filled in. A name the call does not send, a batch, a document, a mutation in a read call, a subscription, a document of two operations, a variable that names a repository, a search whose string is not one of its variables, and a search string that does not name the repository once with `repo:` are refused before anything is sent. Beside `repo:` a search string may hold plain words, quoted phrases of printable ASCII other than the backslash and of letters and digits beyond it, and the qualifiers `is`, `label`, `sort`, `closed`, `created`, `updated`, `in`, `state` and `no`; anything else is refused. A route that sends no persisted operation never reaches the GraphQL endpoint, a persisted operation's route and any route at the endpoint take no query key, and a REST search an adapter sends is held to the same rule against its call's repository. The GitHub adapter built into tehas refuses a GraphQL request whose owner, name or search string is not its repository's, holds its REST issue search to the same rule, and sends gh no command but `api`, and `release download` and `label create` of its own repository. Its `api` refuses an endpoint that names the GraphQL endpoint under another name, such as `graphql.md`, `graphql.json` or `graphql;x`, and a flag that takes a value refuses, as that value, a next word that starts with a dash; tehas gives a value joined to its flag as one word, as in `--description=text` (#3341).
- `tehas plugin check`, `tehas plugin review` and `tehas update` refuse an adapter's route table with a route of no persisted operation at the GraphQL endpoint, with a route of kind GraphQL that declares a query key, with a REST search route that takes free text besides one `q`, `q` in another case, or a key given twice, or with a route of any kind whose path climbs above its root with `..`, so such an adapter is refused at load and not only when it calls (#3341).
- `TEHAS_ADAPTER` is the adapter's selector, not a switch: unset or empty
  selects the adapter the release names as its default, and this release
  takes no other value. Any value, `on`, `off`, `1`
  and `0` among them, stops every command with 78 that names the setting and
  says why. Its row in `api/settings-rules.json` has the new rule
  `selector` and no default. Values are only added within 2.x, and a value
  once taken never changes its meaning (#3327).
- The upstream settings of the adapter (`TEHAS_ADAPTER_UPSTREAM`,
  `TEHAS_ADAPTER_UPSTREAM_SPKI`, `TEHAS_ADAPTER_UPSTREAM_CERT` and
  `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`) belong to a feature of their own,
  `adapter-upstream`, which has shipped: each line is checked by its rule
  and does nothing else yet. `TEHAS_ADAPTER_EGRESS_DENY` and
  `TEHAS_PLUGIN_ORIGINS_<NAME>` belong to the building feature
  `adapter-egress`: a line of one stops every command with 78 that names
  it (#3327).
- The dispatcher, the cycle supervisor, the MCP server and the plugins' gate
  take their ports from the adapter host only where it is installed and the
  host's own units give them its socket directory; this release's units
  give none, so they read GitHub directly, as in 2.0. A release installs
  the adapter host; a checkout installs none. A later release's units name
  that directory; once it is given, a directory that is empty or not
  readable as text, or an adapter host there that cannot be reached, stops
  them with 78 and says why (#3327).
- `tehas github check` and `tehas github writes` keep their names and exit
  statuses; status 1 also says the adapter cannot run now. `tehas github
  writes` prints its report in 2.1 as in 2.0: the core still carries the
  built in GitHub code. It refuses with 1 and a reason in plain words from
  the release that takes that code out of the core, and its name goes in
  3.0 (`api/frozen-2.x.txt`) (#3327).
- The release builds the static programs, the MCP server and the front, with
  musl's C compiler: the MCP server reaches wasmtime, whose build compiles C,
  and the release of v2.1.0-alpha.4 stopped there. The release gate now builds
  what the release builds, with the same script on the same kind of runner, so
  it can no longer pass a commit the release cannot build.
- The dashboard's dock shows a plugin's view through the kit's `<tehas-plugin-view>`, in a frame that allows scripts and nothing else, so the view runs with an opaque origin and now gets its port. A view that failed to load loads again the next time it is opened. An outside page of the host bridge keeps its own frame (#4619).
- A plugin view's page is served with `connect-src 'none'` and `sandbox allow-scripts`, so its scripts can use no fetch, XMLHttpRequest, WebSocket, EventSource or beacon, to any origin, its own among them. Its own images, scripts and imports still load, with no cookie. It runs opaque in the dock and in a tab of its own (`open: "page"`) (#4619).
- A view's files under its version's path, `/_v/<version>/`, and the kit's under `/_kit/_v/<version>/` need no sign-in and carry `Access-Control-Allow-Origin: *` and `Cross-Origin-Resource-Policy: cross-origin`, so the view's modules and the kit's Solid load in its opaque frame. The gate reads no cookie for them. A view with no version, which every view is until a refresh writes one, is served at its plain paths, and its files there, though not its pages, are read the same way, `private, no-store`. A path that reads as one only once it is normalised, a page, and every other path still need a sign-in (#4619).
- When a view in the dock needs a sign-in, its frame asks the person to open the view in a new tab and sign in there, until the view's wait for it runs out. Then the dock says to sign in in a new tab and press the view again, and that press loads it again. The sign-in no longer polls from inside the frame (#4619).
- The mask no longer dies on an environment variable whose bytes are no text: a host that holds such a variable beside its settings now runs the dispatcher, the cycle supervisor and the MCP server as usual, where all three stopped with a panic.
- `plugins` and `adapter` have shipped: both words are in `features` of `tehas api --json`, `flags.adapter` is `true` with `TEHAS_ADAPTER` unset or empty, and `install.sh` from a release installs `tehas-adapter` beside the console. A checkout carries no adapter component: `install.sh` from one leaves the adapter out, says why on one line and goes on, and `tehas status` says the adapter is on but not installed, with that reason, as `checks.adapter` of the health file does. A release holds plugins off, and the plugin settings are checked by their rules and do nothing (tehas-app/tehas-factory#3307).
- `tehas update`, with plugins on, reads the annex folders industry
  pushes beside `vouched.json`, `annexes/<annex>/` with the release's
  `key.pub` and each embedded plugin root, and says each vouched
  plugin's standing. It reads only the folders the set names and never
  follows a link, judging owner, group, mode, type and link count on
  the handle it reads. A folder or file of another owner or another
  group or writable by group or others, a link, a hard linked file, a
  device, fifo or socket, a name holding a control or hidden character,
  anything the layout does not name, a root with no record, a
  missing key, over 1024 files or 64 MiB, an index that differs from
  the files, and a key, repository id, commit or package digest that
  differs from the set each leave the plugin or its annex standing
  `none`, said as a line of the update with its reason; the exit of
  `tehas update` does not change (#4479).
- `tehas plugin` lists each plugin of industry's vouched set after those
  of `TEHAS_PLUGINS`, with its `annex`, no `url`, and its standing:
  `ready` and `embedded`, or `refused` and `none` with the reason. The
  schema of `tehas plugin --json` gains `annex` and a `url` that may be
  null (#4479).
- `tehas update` refuses `vouched.json` when its group may write it,
  whatever the group, and when it is hard linked, so no other account
  can write the vouched set.
- A refusal of `vouched.json` or of an annex package shows the text it
  copies from the file quoted, with every character that does not print
  escaped, as the manifest reader does.
- An annex package is refused when a path in it holds a control or
  hidden character, or when two of its paths are equal once case folded.
- The blessing source takes a second feeder, industry's vouched set of an
  annex's embedded plugins, and the host can read an annex package's
  plugin roots on the package path: each root's index is checked against
  its files, a root's prototype is never read, and the package digest is
  the sha256 of the index. A plugin read so stands embedded, blessed with
  every grant its manifest asks, only while the plugin feature is on and
  industry's set names its annex at the same release tag and key with a
  record equal in name, repository id, commit and package digest. A
  vouched set with any fault is refused whole, and a vouch never blesses
  a plugin installed on its own. No annex package reaches a factory yet,
  so every plugin stands `none` (#4479).
- `tehas update`, with plugins on, reads industry's vouched set from
  `vouched.json` in the instance folder, which industry pushes as the
  factory's account. A file of another owner, one writable by everyone or
  by a group other than the account's own, a link in its place, or a set
  off the format is refused with its reason as a finding, leaves no
  plugin standing embedded, and does not change the update's exit.
  `tehas plugin --json` gains `standing` and `standing_why` for each
  plugin; a plugin of `TEHAS_PLUGINS` stands `none`, installed on its own
  (#4479).
- The engine's parse of a plugin file now answers the `unnamed-import`
  error for a module that can reach the loader's own bindings: one that
  references `$import`, `$exports`, `$exportAll` or `$namespaces`, uses
  `arguments` outside a function, or calls `eval` directly. Such a
  source could call the host with the loader's import, or read a binding
  of the loader where it reads a global, so its imports are no longer
  named in a list; the answer is the error at the position of the reach.
  The optional call `eval?.()` is refused too, and the answer says it is
  an indirect eval refused for caution. The loader refuses each of these
  reaches as well, in the module it compiles, with the parse's reason,
  and so it does a dynamic `import()` whose argument names no
  specifier, anything but a string literal or a template literal with no
  substitution, which the parse already refused: before, such a module
  loaded and could call an interface of the world its list did not name.
- The loader now takes code compiled from strings away before a plugin's
  module runs: the `Function` constructor, the async, generator and async
  generator function constructors, reached as globals or as the
  `constructor` of any function, and `eval` each throw "code compiled
  from a string at run time, which the engine refuses", and a plugin
  cannot put them back. Each is replaced by a function of its own with
  the name and the length of the one it replaces, and the prototype of
  the constructor it replaces, so `instanceof` each kind of function, a
  function's `constructor.name`, and `Function.prototype` with its
  `call`, `apply`, `bind` and `toString` answer as before. Two things
  change for code that compiles no string: the slots take no write, so
  in strict code an assignment to a function's `constructor`, or to
  `Function` or `eval`, throws a `TypeError`; and `toString` of those
  constructors and of `eval` gives the text of the function that throws.
  Before, a plugin could build a string that the
  engine's own `import()` compiled into a reach of any interface of the
  world, which the parse's list did not name. The host's check of each
  call against the plugin's grants stood behind it then and still does.
- The parse and the loader now read a plugin module one way. The loader
  writes the code that imports the module's interfaces and binds its
  exports from the parser's own tree of the module, with every name
  checked as a plain identifier or a plain string and written escaped,
  never from a textual rewrite of the source, and binds the exports
  itself. Both refuse a module the loader's reading of it as a function
  body could read otherwise: an HTML comment between tokens, `<!--`
  anywhere or `-->` with no token before it on its line, an import or
  export name that is not plain, or a text whose tokens, comments or
  syntax differ between the two readings; the parse answers the
  `unnamed-import` error at the place. `<!--` or `-->` inside a string,
  a template, a regular expression literal or a comment is text, and
  `b-->0` is `b-- > 0`: these are read. A module that is not its
  imports, then its code, then at most one export list does not load.
  The loader reads the module's body strictly, as a module is read.
- The loader loads one module per instance: a second call of `load`,
  even after an `unload`, is refused before anything runs, so a script
  that replaced the builtins the loader writes a body with can never
  change how a second module is compiled.
- Both faces read at most 1048576 UTF-16 code units of a source and
  65536 of its tokens and comments, the end of the source counted as
  one; a source past either cap is refused, by the parse with the
  `unnamed-import` error. Both faces refuse a regular expression literal
  that names a group twice, names one with anything but a plain
  identifier, or holds more than 64 named groups, before the parser
  checks its pattern, in the same way; every `(?<` that no `=` or `!`
  follows counts as a named group, inside a class or after an escape
  too, so a pattern can be refused for a group it does not name.
  JavaScript lets two alternatives of one expression name the same
  group; the engine refuses that too, so such a plugin is refused, never
  read. The comparison of the two readings and the search for HTML
  comments now take one pass each.
- A plugin file is refused, in the same way, when it holds:
  - a regular expression literal with both the flags `i` and `v` (`i`
    with `u` is read);
  - more than 131072 UTF-16 code units of regular expression literal
    text in all, each literal counted whole with its slashes and flags,
    every literal, the same one as often as it stands;
  - more than 64 property escapes, `\p{...}` or `\P{...}`, in the
    regular expression literals with the flag `u` or `v`;
  - statements nested more than 64 deep, nested blocks and labels among
    them, or classes nested more than 32 deep, through computed keys too;
  - expressions nested more than 256 levels deep, the statements and
    classes around them counted: parentheses, brackets, braces and
    templates, calls, `import()` and the parameters of functions, chains
    of members, optional links and calls, conditionals, unary and binary
    operators, arrows, functions and binding patterns each count,
    weighted by what each costs the compile in StarlingMonkey, which
    failed on 80 nested parentheses after the parse read them. Every
    nesting the load in StarlingMonkey was measured to fail on, by
    running out of stack, a trap, memory or time, counts at least 342,
    over the cap of 256, save arrows nested in the parameters of arrows,
    which the next cap holds, and a run of one operator, which the parse
    refuses where it runs out of its own stack;
  - arrow functions nested more than 2 deep through the parameters of
    arrow functions, their defaults and patterns among them.
    StarlingMonkey reads an arrow's parameters twice, so each level
    doubled what the load cost: 19 levels of `(a=`, 160 bytes, trapped
    the instance, and 18 left 114 MiB of the 128 MiB a run is given; at
    2 levels, within every cap, the shapes measured highest left up to
    125 MiB;
  - a number literal of more than 1024 UTF-16 code units, in any base, a
    BigInt or not;
  - in module form, a hashbang line at its start, which the loader's
    body does not hold.
  The largest regular expression text measured in real plugin and
  library code is about 84000 code units in one file, the deepest real
  expression counts 194, and real arrows nest at most 2 deep through the
  parameters of arrows. A source nested past the cap of expression
  depth, or one that runs the parser out of stack all the same, is the
  `unnamed-import` error, never the `syntax` error. The loader also
  refuses a body it writes longer than 32 times the module plus 64 code
  units, with "a body of the loader longer than 32 times the module plus
  64 code units", which no source within these caps reaches: the widest
  a module grows is an import of names of one character, about 15.5
  times. A `let` of many names no longer takes the parser a time that
  grows with the square of the names.
- A plugin file is also refused, in the same way, when it holds more
  than 8192 declared names, more than 18432 identifier tokens, more
  than 8192 statements or more than 2048 elements. Declared names are
  every name a scope declares,
  each name of a function or class expression and each specifier of an
  export list, in every scope; a `var` counts once in each scope from its
  block out to its function or the module, so names times depth is
  bounded too. Identifier tokens are the tokens the
  parser reads as a name or a private name, keywords used as property
  names, as in `.catch` or `.default`, among them. Statements are every
  statement and declaration, in every scope. Elements are each class,
  each element of a class (a field, a method, an accessor, a static
  block), each element of an array pattern, holes among them, and each
  spread or rest element. Without these caps the load
  of a module of about a MiB of declared names, or of uses of them, went
  past the 128 MiB the operator gives a run, and so did a `var` of 8191
  names 62 blocks deep, 127 classes of 256 numeric fields in the default
  of one arrow (140 MiB) and an array pattern of 65517 holes (183 MiB).
  The largest admitted real files measured hold 3858 names, 17776
  identifier tokens, 5241 statements and 871 elements, so the cap on
  identifier tokens sits close over the
  largest real file. A refused file, a vendored library among them, is
  the `unnamed-import` error whose message names the cap it passed. A
  raise of a cap goes with tehas-app/tehas-factory#4537.
- The loader writes each distinct specifier of a module once, as an
  entry of `$namespaces`, and each imported name as a reference to that
  entry, no longer as the whole specifier again for each name.
- The build of the engine answers the laws of `tools/engine/laws.mjs` in
  V8 and in StarlingMonkey, the engine that ships, and a failed law
  builds no wasm. For each source the laws name, loaded on an engine of
  its own, or after the one first module a law of a second load loads on
  that engine, the module gets no binding of the loader and no interface
  of the world beyond its own imports. The sources are the inputs that
  reached the loader's import before this change, and walks to a caller,
  indirect eval forms, `with`, computed access to the global object,
  `Reflect` and `import()` of a data URL: the sources named, not every
  source there is. Each of them that should load is pinned to load and
  run to its end, each that compiles a string is pinned to be refused by
  the loader there, and each whose two readings part is pinned to be
  refused by the loader, for its reason. A module that compiles an
  `import()` of a world interface from a string, by each constructor and
  indirect eval, and calls into it is refused before any call of the
  world: in StarlingMonkey the laws log every call of the world's
  functions, by any route, and know the engine's own module namespaces.
  A second load after a script replaced `JSON.stringify` or methods of
  strings and arrays is refused with nothing reached, and a script that
  writes `Function` is refused. After a load, functions are instances
  of `Function` and the methods of `Function.prototype` work, a
  module that compiles no string leaves what it leaves where nothing is
  sealed, `instanceof` each of the four function constructors, the
  constructor's name and co's `isGeneratorFunction` answer for each kind
  of function as where nothing is sealed, and in strict code an
  assignment to a function's `constructor` throws a `TypeError`. An
  `import()` of a world interface through a concatenation, a join, a
  template with a substitution or a variable is refused by both faces
  with one reason, before any call of the world. Both
  faces answer within a fixed
  bound a module of about a MiB with 8191 import declarations, a regular
  expression of 130001 alternatives that each name one group, refused,
  one of 64 named groups and fifty thousand alternatives, read, the same
  with a hundred thousand, past the cap of regular expression text,
  refused, and a module that imports two thousand names from one
  specifier of 900000 characters. Each cap above is timed at the full
  size it admits and one past it, and so is one module that holds both
  the regular expression text at its cap and a `let` of names to the cap
  of names. In StarlingMonkey the laws hold the engine's memory after
  each face to the 128 MiB the operator gives a run, and load the five
  modules of names and their uses measured highest, one of them filled
  to the cap of identifier tokens and one a `var` 62 blocks deep at the
  caps, and five modules at the cap of elements, filled with literals
  to the cap of tokens, at the top, in arrows and in arrows the module
  calls, three times each,
  each time on an engine of its own; the highest a law measured is
  113 MiB, and the highest any measured source within the caps left is
  125 MiB, under the limit of 128 MiB. 16300 class expressions in the
  defaults of two nested arrows are now refused at the 2049th class.
  The build holds a table of every node type the pinned parser makes,
  with the cap that counts it or the most memory measured for as many
  of it as the caps admit, and fails where the parser makes a type the
  table does not list. In StarlingMonkey the loader refuses every
  property escape today, where the parse reads them. A failed law no
  longer leaves its temporary copy of the engine behind (#4481).
- The adapter host loads the route table and persisted operations installed beside the adapter's component, `libexec/adapter/dist/routes.json` and `dist/operations.json`, when it starts, through the same read as vetting: each file is read as vetting reads it, never through a link and to vetting's cap. Each persisted operation must be one the factory's own corpus of the GitHub adapter's documents names, and its text must be of the sha256 that corpus gives it; the sha256 the plugin writes beside its text is never taken. The host does not yet hold the table to the routes hash of a vetted entry, which it does not have (tehas-app/tehas-factory#4610). A table that names another operation, a text one byte off, a route variable with no source or a source of no variable, a route of any kind (rest, graphql or sink) that takes a repository's owner, repo or name from the port call or the adapter, a route whose first segment is not a plain literal, a rest route anywhere but under `/repos/` of the instance's repository with each place holding the instance's own word, the owner's place its owner and the repo's place its repo, or one that names `repos` or `networks` past them, a graphql route anywhere but as a POST to the GraphQL endpoint, a query key named for a repository or an account, such as `repo`, `repository_id`, `owner`, `org`, `user`, `login` or `nameWithOwner`, or any other route the request gate refuses holds the adapter with the reason, and every call then answers as a host that cannot be reached. A sink route is no request the request gate begins, so the host leaves it out of the gate's plan and the blobs serve it. The gate of each call is granted the table's origins and the instance's repository, and a persisted GraphQL read sends the operation's text with the repository's owner and name from the instance and the rest from the call's typed arguments, with a body of up to 20480 bytes. Each port call now tells the host which port method it is, with the values it was given, so the request gate begins that method's call from the table: a persisted read of a routed method passes the gate for the repository `TEHAS_REPO` names, with the call's own values filled in. The host reads `TEHAS_REPO` from its environment; where a table is installed and `TEHAS_REPO` is not set, or is not `owner/name`, the host holds the adapter with that reason and sends nothing. A method the table routes nothing of is refused as before, and a table that names no port method, as the GitHub adapter's own table does today, loads and routes nothing, so every call is refused as off its routes. The host fills the arguments of a persisted read from the port call that the GitHub adapter's own replay fills: a ticket's history gives its number and the item types asked, a branch or a tag its ref, a list of changes its states, order, direction and head branch, or its numbers in the ten aliases the document asks, and a board's ask of changes its states and head branch. Where no word can carry what a call asks, the call is held and nothing is sent: a change filter with a mark or with more than ten numbers, a ticket filter that narrows the list, the recent tickets, the count or the tickets closed since a time, a board's ask whose ticket filter narrows its open work, a work item or its closed work, a board's ask of changes narrowed past its states and head branch, and a history of no kind or of a kind no item type gives. A held call answers as an unrouted one does: the request gate refuses its request as off the call's routes. A value the route's type does not take, such as a ticket key that is no number, a number past ten digits or a branch whose ref is longer than 255 bytes, is refused by the request gate, and nothing is sent. Some routed methods are still refused at every call, because the GitHub adapter's replay defines no words for what their routes ask yet: the search text `q` of `tickets.count`, `tickets.search`, `blueprints.search` and `tickets.find_marked`, the `label` of `ticket-writes.ensure_mark`, the `ref` and `check` of `code-host.branch_checks`, and the ten number aliases of `tickets.what_are`; so is any route that needs a window, a depth, a mark, an intent, a rev or a ticket's text. No release carries a table yet, so with no table installed the host serves no persisted read and every routed call is refused as off its routes; once a table is installed, a host whose unit gives it no `TEHAS_REPO` holds the adapter, and the unit gives the host no `TEHAS_REPO` before 2.1.0-rc.1 (tehas-app/tehas-factory#4286).
- A release ships the adapter component of the github plugin's
  `v1.0.0-rc.4` in place of `v1.0.0-rc.3`.
- A release ships the adapter component of the github plugin's
  `v1.0.0-rc.5` in place of `v1.0.0-rc.4`.
- The plugin gate serves a view's files also under `/_v/<version>/`, and
  the kit under `/_kit/_v/<version>/`. A view's version is a digest of the
  view's contents, 16 lower-case hex digits, made when a refresh puts a new
  view in place, so a refresh that changes any file changes it. The kit's
  version is the start of the sha256 of the kit's manifest. A file there
  is sent with a `Cache-Control` of `private`, `immutable` and a `max-age`
  of one year, and no `Vary: Cookie`, since the gate reads no cookie for
  it; a browser loads it in a view's opaque frame, as a check in
  headless Chromium shows. Pages and plain paths stay `private,
  no-store`, and so does a kit file whose bytes do not match its
  manifest line. A navigation to a view's plain path, or to a version
  that is not installed, is sent on to the installed version's path; a
  fetch of a version that is not installed is 404. A view's relative
  address of the kit, `_kit/island.js`, is sent on to the kit at its
  version. A view put in place by an earlier tehas has no version and is
  served at its plain paths until its next refresh; its files there,
  though not its pages, are read with no session, `private, no-store`.
- `tehas plugin check`, `tehas plugin review` and `tehas update` refuse an adapter whose route of kind `graphql` names an operation its `dist/operations.json` does not hold, or holds as another type, a query when the route leaves its type out (#4569).
- They also refuse an adapter whose `dist/operations.json` names an operation twice, or whose `dist/routes.json` gives a port method or an intent field twice, or declares a variable twice in one route. Before, a repeated name was read one way or the other without a word (#4569).
- The mask of the console and the other programs now hides every secret value of its settings, however large or many. A value is matched as the mask reads the text, without invisible format characters. When it cannot, it hides the whole text, and the MCP server refuses to start rather than leave a value out.
- The vetted list of our own plugins has its shape, still being built: `api/vetted-list.schema.json` and the signers file's `api/plugins-signers.schema.json` ship from 2.1.0-beta.3, both frozen at 2.1 and only added to after it. A vetted entry names its `version` beside its `commit`. The list's reader holds the release rules of tehas-app/tehas-factory#4145: it remembers every release it has seen vetted, refused ones too, and refuses a tag moved to another commit, a plugin from another repository, a release asking more than it did and a new grant without a minor bump, and it approves a pin only when the entry's version is the manifest's at the pin. The signers file names a repository by its numeric repository id only, and the blessed list `api/plugins-blessed` does too, digits with no leading zero; a node id is refused. Nothing fetches, stores or applies a vetted list yet (tehas-app/tehas-factory#3302).
- `<tehas-plugin-view>` answers a view's `ready` with the host's context first: the factory it shows (or none), the view's id, the theme, the locale, the channel's version and the version the frame was loaded from. It carries nothing of the person. The page gives the first four in the attributes `part`, `view`, `theme` and `locale`. A `part` outside its grammar loads no view (#4620).
- `<tehas-plugin-view>` relays a view's `request` and `subscribe` through the relay the page sets on it, and returns `response`, `event` and `end` to the view. It makes no network call of its own. A request is answered with `response`, or with `end` when there is none to give: `no-relay` when the page set no relay, `failed` when the relay failed, or the relay's own word, such as `reload`; a call the element refuses gets `error`. A well formed call may be up to 16 MiB, counts toward the view's rate but not its load limit, and a stream's events count toward neither. The element holds at most 8 calls in flight for each relay across its loads, and 4 open streams a load. It and the request and subscribe schemas refuse a path that holds, before the query, `//`; `%2E`, `%2F`, `%5C` or `%25`; `%3B` or `%3F` right after a dot or dot dot segment; `%C0` or `%C1`; or U+FF0E, U+FF0F, U+FF3C, U+2215, U+2024, U+2025, U+FE52, U+FE68 or U+FEFF, raw or percent-encoded (#4621).
- When a relayed call ends `reload`, the element shows "A newer version is ready" with a Reload button outside the view's frame, and the button, which takes only a person's click after a quiet half second, loads the frame again. The first `src` the page sets after the press, on the same origin, keeps the view's relay; a page that sets it after an await calls `preventDefault()` on the `tehas-plugin-view:reload` event. A change of `part`, from none to a factory too, drops the relay (#4621).
- The view's error texts for `too-large` and `busy` now name the relay: "The message is over 65536 bytes, or a call over 16777216." and "A press is in flight, or 8 calls or 4 streams are open." (#4621).
- `sudo ./bootstrap.sh plugins <user>` gives the dispatcher, the cycle supervisor, the MCP server and the plugins' gate of `<user>` the adapter host's socket directory: for each of `tehas-dispatch.service`, `tehas-cycle@.service`, `tehas-mcp.service` and `tehas-plugin-gate.service` it writes the drop in `~/.config/systemd/user/<unit>.d/tehas-adapter.conf` with `Environment=TEHAS_ADAPTER_SOCK_DIR=/var/lib/tehas/<id>/sock`, the directory the adapter host's unit binds in. Root reads and writes the drop ins as `<user>`, never as root, so a link `<user>` planted reaches nothing `<user>` could not write. A drop in there that bootstrap did not write, or one `<user>` cannot write, stops the run before any change. When the instance moves to another login user, every former member leaves the group first; bootstrap then removes, as each of them, the drop ins it wrote for that instance, leaves one it wrote for another instance without a word, and names each other one it leaves. When that removal fails or does not end within 10 seconds, it names that user's drop ins for removal by hand and goes on with the move. Without the plugin part no unit names the directory (tehas-app/tehas-factory#4669).
- `sudo ./bootstrap.sh plugins <user>` and `root` take the adapter host's upstream, the values of the instance's `TEHAS_ADAPTER_UPSTREAM`, `_SPKI`, `_CERT` and `_CERT_KEY`: `--upstream <https url> --upstream-spki "<pin>[ <pin>]" --upstream-cert <path> --upstream-cert-key <path>`, or `--upstream direct` for none. The unit `tehas-ad-<id>.service` then carries the upstream and its pins and loads the certificate and its key as systemd credentials; a run without the options keeps what the unit has. Keep the two files root's in `/etc/tehas/upstream/<user>/`: a source root cannot read, one another account could change, or a key its group or others may use, stops the run with 78, and a value out of its form with 64, before any change. The release installer takes the four options and hands them to bootstrap (tehas-app/tehas-factory#4677).
- `install.sh` stops with 78, before it changes anything, when the adapter host's unit and the instance's settings differ on the upstream, and names the `plugins` run that writes the instance's values (tehas-app/tehas-factory#4677).
- The adapter host's unit is not restarted after systemd stops it with 243, its exit when it cannot load a credential the unit names (tehas-app/tehas-factory#4677).
- The plugin engine is pinned in `api/engine/pin`: the release of tehas
  that carries it, from v2.1.0-beta.2 on, the commit it was built from,
  the sha256 of its component and of its `.wit`. A law holds the pin's form and that
  the `.wit` the engine check is tested on is the pinned engine's. Nothing
  runs the engine yet (tehas-app/tehas-factory#3301).
- `tehas plugin` and its `--json` form now answer while a release holds
  plugins: each plugin is shown off, with the reason, and the adapter is
  shown in its own row with its tag, commit and digests (#3307).
- `sudo ./bootstrap.sh plugins <user>` refuses a recorded instance whose view under `/var/lib/tehas/<id>` is gone when its sudo rule does not name that user, even when the user has made the instance directory again: such a directory is no proof the instance is theirs. It says so, and names what to clear when that instance is gone for good, in the order `host/docs/bootstrap.md` gives: its rule first, its units, `/var/lib/tehas/<id>`, every member of its group `tehas-<id>` (`gpasswd -M ''`), its users `tehas-ad-<id>` and `tehas-op-<id>`, every program that still holds the group (`loginctl terminate-user <user>` and the cron and at jobs of each user that was in it, or a reboot) and each set group ID file of the group, keeping the group itself with no members, since a freed group id is handed to the next group made, and last its record `/etc/tehas/instances/<id>`; with the group kept, bootstrap refuses a new instance at the same path: to use that path again, root renames the group (`groupmod -n tehas-<id>-gone tehas-<id>`), which keeps its id taken, then runs bootstrap, or the instance is made at another path; with the instance directory gone as well, it points there. The group `tehas-<id>` holds the login user alone: bootstrap takes every other member out of it, such as the user the instance was made for before it moved. That user leaves the group at once in `/etc/group`, and bootstrap says so: its programs that run now keep the group `tehas-<id>` until they end, and until then they still reach the instance's `fetch` and `staged` directories under `/var/lib/tehas/<id>`; bootstrap ends none of them. `loginctl terminate-user <user>` ends its user manager and its sessions, not its cron or at jobs, which a reboot ends. A set group ID file of the group `tehas-<id>` that it made while it was a member keeps the group past both: root finds those with `find / -path /proc -prune -o -type f -gid <gid> -perm -2000 -print` and removes them. They do not reach the adapter host's sockets once the run has restarted the units, since the units carry the login user's uid, are restarted if they run, and the adapter host closes a connection from any other uid. An empty member, as of a doubled comma, is skipped. Bootstrap asks the system manager about, enables and restarts only the instance's own units, and refuses any other unit, or an id not shaped as an instance id, before `systemctl` runs (tehas-app/tehas-factory#4214).
- `sudo ./bootstrap.sh plugins <user> --repo <owner/name>` gives the adapter host its repository: the unit `tehas-ad-<id>.service` carries `Environment=TEHAS_REPO=<owner/name>`, so a host with a route table installed no longer holds the adapter for want of one. Root does not read the login user's settings, so the value comes as the argument, and is held to `owner/name` before anything is written: one slash, and each side one or more ASCII letters, digits, dots, dashes and underscores, the rule the adapter host and the settings hold `TEHAS_REPO` to. Any other value, such as one with a space, a newline, a quote, `$`, `%`, `;`, a backslash or a second slash, stops the run and changes nothing. Without `--repo`, a run keeps the repository the instance's installed `tehas-ad-<id>.service` carries, read only from a regular file owned by root that its group and others cannot write, only from its one `Environment=TEHAS_REPO=` line, and held to the same rule; where there is none, it stops before any change, names the command with `--repo` and says why. `sudo ./bootstrap.sh root <user>` takes `--repo` too, and a `--repo` given wins over the unit. `install.sh` prints the plugins command with the instance's `TEHAS_REPO` filled in (tehas-app/tehas-factory#4286).
- Where the operator's adapter host serves a cycle's ports, more of the cycle's GitHub calls go through it instead of gh: the comment that says why no cycle started, the comment on an issue whose images or files refused its start, the issue writes the cycle's relay makes for the container, and the removal of `needs-human-attention` before a restart. There the start asks the app for the cycle's narrowed token only and holds no `GH_TOKEN` of the app's, and the relay asks `tehasbot github-token` for no token. The cycle's container is given its token as before. There a start whose issue links an image in GitHub's user attachments of a private repository is refused with the attachment comment, until the attachment check moves to the ports. `tehas-cycle finish` still needs gh on PATH: it finds gh before it runs, and the push keeps the host's git credential as before. Without the adapter host, nothing changes (tehas-app/tehas-factory#4373).
- Where the poll takes its site from the adapter host, it reads the repository's name through the code host and runs no gh: it does not ask for the GitHub App's token, and a name the code host cannot give stops the poll with the line of an unreadable name. On that path the reads still owed to gh (the poll's refresh reads, auto finish's issue read, the settle of a 1.x write, the label events and the push probe) fail closed, and the poll holds or waits. On that path the poll record's call count counts the port calls the poll made. Where the poll reads GitHub directly, nothing changes (tehas-app/tehas-factory#4373).
- The adapter host's unit `tehas-ad-<id>.service` is not restarted after the host stops with 78, its exit for a setting or a record it cannot use: `RestartPreventExitStatus=78`. Before, systemd started it again until its start limit, each time meeting the same fault. Fix the cause the journal names, then start the unit (tehas-app/tehas-factory#4421).
- The settings of the adapter's upstream now have their shapes:
  `TEHAS_ADAPTER_UPSTREAM` an https address or `direct` for none, and
  `TEHAS_ADAPTER_UPSTREAM_SPKI` one or two sha256 pins of the upstream's
  server key, which an upstream needs. The lines are checked by their
  rules and do nothing else yet (#4421).
- The feature `adapter-upstream` has shipped. Its four settings,
  `TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
  `TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`,
  are public, and each is checked by its rule. In this release no part
  of tehas speaks to an upstream yet: `sudo ./bootstrap.sh plugins
  <user>` writes the four on the adapter host's unit
  (tehas-app/tehas-factory#4677), and the host loads them when it
  starts and stops with 78 when one is missing or malformed. An
  upstream named without its pins stops every command with 78, naming
  both settings. An upstream named without
  its client certificate or that certificate's key stops every command
  with 78, naming the upstream and the missing setting, and a
  certificate without its key, or a key without its certificate, stops
  every command with 78 naming both. In `tehas api --json`,
  `flags.adapter-upstream` is now `true` while `TEHAS_ADAPTER_UPSTREAM`
  is unset, empty, `direct` or a well formed upstream, and
  `adapter-upstream` ends `features`.
- `TEHAS_ADAPTER_EGRESS_DENY` and `TEHAS_PLUGIN_ORIGINS_<NAME>` move to
  the building feature `adapter-egress`. A line of either still stops
  every command with 78, and now names `adapter-egress`. `flags` in
  `tehas api --json` gains `"adapter-egress": false`, and the new
  setting `TEHAS_ADAPTER_EGRESS`, off by default, stops every command
  with 78 when on or 1, as `adapter-egress` is still being built
  (tehas-app/tehas-factory#4421).
- The pins step of a tag run gives a slow page of releases more time: it stopped on `cannot read cli/cli: timed out` while GitHub answered. It reads each tool's releases without a credential, a page of a hundred releases at a time, and a page of cli/cli's is about 4 MB; each such read of GitHub's API was held to 30 seconds, so a slower link to GitHub timed out. An anonymous read of the API now has 120 seconds a page. That cause is inferred from the code and a fake GitHub, not measured on the runner that failed; a connect that stalls past its 10 seconds also ends as `timed out`, and this change does not touch that case. `tehas update` and the platform read hold their anonymous reads to their own 60 seconds in all. Each file of an anonymous update download has its own bound: the tarball's first read, of the release, may take up to its 120 seconds before its fetch, both inside 600 seconds, and its .sha256 and .minisig each have 60 seconds of their own, so a slow tarball leaves them their time. When GitHub limits the runner's address, the step now says so with the time it is asked again after: `cannot read cli/cli: GitHub limits reads from this address with no credential; try again after <time>`, where it said `the budget is spent until later`. The time is GitHub's reset for a spent budget, a secondary limit's wait, or a minute where GitHub named none (tehas-app/tehas-factory#4427).
- A release ships the adapter component of the github plugin's
  `v1.0.0-rc.6` in place of `v1.0.0-rc.5`.
- From v2.1.0-beta.3 a release publishes one signed tarball per architecture with its `.sha256` and its `.minisig`, and nothing else beside it. The installer, the front, the plugin lists and the plugin engine are inside the tarball, under its one signature. Nothing installs or loads the engine yet.
- The adapter host now knows the factory's own account from the
  instance's records: the dispatcher, the cycle supervisor and the
  plugins' gate name the bot's user id from `state/account-ids` with each
  handle they open, and only a bot with that id is the factory's own.
  Before, the factory did not see its own comments and pull requests on
  an instance served by a plugin. A plugin that names an account the
  factory's own itself is refused, and a comment is edited only where
  the plugin reads it as the factory's own (#3327).
- A tree's version now names the newest version tag (`v` and a digit), not the newest tag of any kind. This is the version an install from a checkout stamps, the version `tehas update` reads of a tree, and the describe line the wiki shows for a commit.
- The adapter host now sends the body of a REST write (POST, PATCH, PUT
  or DELETE) up to 512 KiB, room for the longest GitHub comment. Before,
  it refused every REST write that carried a body. A GET or HEAD still
  takes no body (#3327).
- A ticket write now names its issue to the adapter host, beside its key, as a blueprint or a change write does. A route shared by tickets, blueprints and changes that binds the issue now holds a plugin's write to the issue the call names: a write the plugin sends to any other issue is refused with nothing sent. A ticket of a tracker of its own names no issue number, so its write is refused on such a route (#3327).
- A refusal of a plugin manifest, a skill's frontmatter, the vetted list
  or its default entries, an annex package, an entry of an annex folder,
  dist vetting, or a plugin's commit or folder as `tehas update` and
  `tehas plugin` read it now quotes a text it copies unless the text
  passed a grammar check, as a
  well formed key, name, word, id, ask or dist path, and is at most 48
  characters. A parser's message that can hold the file's own characters
  is always quoted, the HTML tokenizer's among them; one of fixed words,
  why a manifest is not JSON or an address does not parse, shows as it
  is. It escapes every
  character that does not print or prints blank, and cuts the text to 48
  printed characters, with `…` where it was cut. A path of a package
  index or of a plugin's commit or folder is always quoted and keeps its
  start. A schema path and an entry of an annex folder keep their end. A
  malformed index line shows whole when it fits, else its first fault
  with at most 16 printed characters before it.
- The pinned Node moves from 26.13.1 to 26.15.0.
- The pinned gh moves from 2.105.0 to 2.107.0.
- The pinned shellcheck moves from 0.11.0 to 0.12.0.
- The pinned Pi moves from 1.5.2 to 1.10.0.
- The pinned ctx7 moves from 0.12.2 to 0.13.3.
- The pinned parallel-cli moves from 0.9.4 to 0.11.4.
- The pinned Playwright moves from 1.65.1 to 1.66.0.
- The pinned Rust moves from 1.100.0 to 1.100.1.
- The pinned codebase-memory-mcp moves from 0.12.1 to 0.13.0.
- The pinned solid-js moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/signals moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/web moves from 2.0.3 to 2.0.5.
- The pinned @solidjs/html moves from 2.0.1 to 2.0.3.
- The pinned parallel-cli stays on 0.11.x: 1.1.0 is a new major
  version, and that move is a person's call.
- Security: a plugin that cannot answer never lets work past its gate.
  The operator gains a door: it listens on the socket given on its
  standard input, checks with the kernel who connects before it reads
  the ask, takes the run's place from its own cap, and runs the
  component with the four ports it links, `fs`, `log`, `git` and
  `model`; the other two of the six the world imports, `wasm` and
  `run`, are stand ins that refuse by name. Only the instance's login user,
  holding the instance's group, gets a run. The answer comes back keyed
  to its ask, so a reply left by an earlier ask never reads as this
  ask's answer. A gate asks the door one way and reads the ending the
  same way everywhere: every ending other than an answer that came back
  and says `allow` holds the act, whatever the grant's policy, and the
  held line says the reason. A core or an operator that dies before an
  answer, or halfway through one, leaves no answer on the channel: the
  call is cut and reads unavailable, and nothing of what came is read as
  an answer (part 1.2, decisions 30 and 32, #3300). The door is off by
  default: no unit starts it yet, and no host program asks it yet.
- The release now ships one default vetted entry, for the GitHub adapter, at `api/plugins-default`. The entry is trusted through the release's own signature, its list serial starts at 1 and rises with every change to the file, and it has no expiry until the signed vetted list. The release binds the entry's repository: a law holds that the entry names the one repository the release fetches the pinned adapter asset from. At run time the entry admits nothing by itself: it is what `tehas plugin --json` shows the adapter's serial from, and the serial of the signed vetted list comes first once the host accepts one that covers the adapter and the commit the release pins (#3345).
- The release gate of a release candidate or a final now runs the property
  tests of the page models at the larger number each writes beside it, on a
  GitHub-hosted runner, before the Kani proofs, which wait for them. Such
  a green run is titled `release-gate <commit> with proofs and property
  tests`, and only a run with that title gates a release candidate or a
  final: an older green run of the bare title no longer counts, and the tag
  task starts a new one. An alpha or a beta skips the property tests as it
  skips the proofs (tehas-app/tehas-factory#4357).
- A board read of open changes now answers `unread` of `cut` where the
  adapter serves a change's closing blueprints although the read did not
  ask for them, as it already does for a change's files, siblings and
  activity (tehas-app/tehas-factory#4405). Where the read asks for them,
  the list is answered whole.
- A board read now answers `unread` of `cut`, and no longer `unread` of
  `malformed`, where the adapter serves an item past the windows the read
  asked for and that item does not read, including the open changes read
  whose list holds one change that does not read and one past the ask. An
  item within the asked windows that does not read still answers
  `malformed` (tehas-app/tehas-factory#4406).
- The adapter host bounds the handles one caller's connection holds at
  once, not every handle it ever opened. A program that lets a handle go
  now tells the host so, and the host frees its place and the adapter's
  own resource behind it, so a long running caller no longer finds every
  open refused once it has opened thirty two handles. Letting a handle go
  waits for nothing, asks no pin and makes no write; an older host that
  does not know it answers it as unknown, and the caller goes on (#4447).
- A plugin whose view entry is not an `.html` page in `dist/view/` is now
  refused when its manifest is read; the host frames a view's entry as it
  is, so the entry is the page and the page loads the view's scripts.
  Every vetted plugin already names a page (#4523).
- A release now downloads the github plugin's adapter component, checks its
  hash and unpacks it in a job of its own, which holds only read access to
  the repository and none of the signing secrets. The release job takes the
  component from that job's artifact, checks the file against the pin again
  before the pack, and the pack checks it once more before it writes. (#4543)
- The adapter host now loads an installed plugin's route table only
  under the routes hash of the vetted entry the release ships beside it
  for the adapter's plugin, and only where a routes file is installed
  beside the component and the installed component is the one the
  release's pin names: a table that is not that hash, or a component
  installed beside a routes file that is not that sha256, holds the
  adapter with the reason, and nothing is sent under it. A release
  whose pin and whose default entry name another commit, version or
  component holds the host too, with a named reason. Where no routes
  file is installed there is no table, no wire and no hold, and the
  host does not compare the component with the pin.
- The host now checks the answer of every persisted read before the
  adapter sees it, from the request that asked it: the root of the
  answer is the instance's repository because the request names it, a
  reference to another repository passes only as a stub of its
  coordinates, the `viewer` passes as the credential's own account, and
  an item of `nodes(ids:)` is refused whoever it is. An answer with a
  node the check cannot prove is refused whole, and its reason names
  the count of the held nodes and nothing else of the answer. One
  closing pull request of another repository that arrives with content
  holds the whole read of its page, for the closer is past a stub's
  coordinates and the page is read whole or not at all. A rest answer
  is no persisted read and is not walked (#4610).
- The adapter host now holds a plugin's edit of a comment to the
  factory's own comments: the host sends the write only when it has read
  that very comment in the same call, from the same origin and path the
  write goes to, and the supplier named its author the factory's bot.
  Every other write of an issue comment is refused with nothing sent;
  review and commit comments are not held yet (#4681).
- The adapter host no longer holds a whole list read when one of its
  issues is closed by a pull request of another repository: such a
  closer, or one whose repository is no longer known, is cut down to
  its coordinates, its number, state, url and repository kept as the
  answer gave them and its title, author, labels and other content
  dropped, and the rest of the answer passes as it came. The line for
  a cut answer names the count of the closers cut and nothing else of
  the answer. A node the check cannot prove anywhere else, at a
  closer's own list of issues or otherwise, still holds the whole read
  (tehas-app/tehas-factory#4798).
- A repository may add left out paths of the narrow plugin view with a
  `[plugin]` table's `left-out` array in its root `tehas.toml`: a
  repository may add paths and never remove a default, and a table that
  tries to drop one is refused rather than read. Part of #3298.
- A plugin run now holds to its part 1.4 budgets: the call past 10,000
  host calls answers `budget` and the run goes on, and the bytes a run
  reads through its file calls are held to one pool of 256 MiB, a read
  past it answering `budget`. A read that would go past the pool spends
  what is left of it, so every later read of a non empty file of that
  run answers `budget` too.
- The plugin world's `budget` error now names the read, token, module and
  host-call budgets a run can spend (#3297).
- A host call the run turns away because its time is up, or because its
  calls past their deadline are still running, still counts toward the
  10,000.
- The fixed fuzz corpora of the plugin path parsers now run as ordinary
  tests of the gate, so a parser that starts accepting what the spec
  refuses fails the gate without a campaign.
- A `/state` the operator cannot count now answers `unavailable`, no
  longer `too-large`. Removing the last file of a `/state` directory
  also removes the directories it left empty, so a later list or stat
  of such a directory answers missing.
- A write or remove of `/state` itself answers `refused`, as a
  directory does.
- Runs of one plugin that write or remove in its `/state` at the same
  time now take turns: a run waits for the other run's write or remove
  to end, within its call's deadline, and answers `timeout` if it does
  not end in time. A failed write of one run no longer leaves behind
  directories another run made.
- A file call starts no change to the disk past its deadline, under
  `/out`, `/work` and `/state` alike: a write or remove that answered
  `timeout` no longer lands later, except for the one step it had
  already started. A write or remove under a `/state` that is a link
  answers `unavailable`.
- The operator's file opens follow no link: a path with a link at any
  step is refused, never followed, and a device, fifo or socket placed
  in a run's root is refused at once, without a wait. Writes, listings
  and removes go by opened handles under the run's own directories, so
  nothing a name leads to can answer for an entry. Part of #3298.
- Each asked run now gets its own fresh run directories under the
  operator's own directory, standing at 0700, and they are taken away
  when the invocation returns, on every path it ends by, except that a
  mount found under a run is left standing with the run's set and the
  cleaning reports it. A run refused a full cap makes no directories at
  all. A plugin's kept files stand in its own directory beside the
  runs, kept between its runs and standing apart from every other
  plugin's. Part of #3298.
- The door has no asker yet: no host program asks it, and the plugin
  switch still refuses to turn on. Part of #3298.
- The two ends of the plugins' `git.*` channel exist, but neither is
  wired into a plugin run in this release. The plugin operator's end
  links all ten `git.*` functions and would forward each call to core
  under the call's deadline (10 s) and the run's grants. Core's end
  answers from its own clone with fixed git commands, the left-out
  files absent at every commit. Its git runs at the top of the clone,
  whatever `core.worktree` the clone's own config names, so every path
  is named from there; the fixed options keep the clone's own diff
  prefixes, `diff.relative` and submodule form from changing the lines
  the left-out files are found by.
  Core's git reads no config of the host or the system but a file the
  clone's own config includes, and pins over the clone's own: no hook,
  pager, editor, prompt, credential helper, signature check, file
  system monitor, external diff or attributes file the config names, no
  transport and no lazy fetch. No program these settings, a filter, a
  text conversion or a diff driver name runs for any call, an included
  file's settings among them. `git.status` runs no filter. A file whose
  stat data match those the index holds, and were not taken in the
  same tick the index was written, reads as the index holds it, so a
  file checked out through a filter, a git-lfs one among them, reads
  unchanged until its stat data change, by an edit or a touch alone,
  then modified. Any other file is read
  once, never through a symbolic link, and compared with the blob the
  index holds: first as its bytes are, then, when neither has a NUL in
  its first 8000 bytes, with CRLF line ends read as LF and each
  expanded `$Id: ...$` read as `$Id$` on both sides. So a fresh clone with
  `eol=crlf`, `ident` or `core.autocrlf` reads unchanged, and a change
  made only of line endings is not listed, though git calls it
  modified. A file that has to be read and is over the read cap, or
  one that is not a regular file when it is opened, reads modified.
  An entry the index marks
  skip-worktree or assume-unchanged reads as the index holds it, and a
  submodule is not read. `git.status` answers missing on a clone with
  no work tree. `git.log` and
  `git.blob` read the root commit's paths whatever the clone's
  `log.showRoot`.
  The channel has one version, and a frame that is cut short, carries
  extra bytes, claims more than a cap or holds an argument of the wrong
  shape is refused with a named error. A git path that is a pathspec
  magic is refused, and a call refused by these rules sends nothing.
  `git.head` answers the run's commit, not the clone's HEAD, and `HEAD`
  in any other git call names the run's commit too; a revision that
  names another HEAD, such as `main-worktree/HEAD`, `ORIG_HEAD` or
  `origin/HEAD`, is refused. `git.status` lists tracked changes only;
  `git.log` answers at most 1000 commits, whatever `max` asks;
  `git.blob` answers missing for a blob no commit shows at a path, a
  merge included; and a path the channel cannot carry, a name that is
  not UTF-8 among them, is left out of listings (#3298).
- The plugin operator links `model.chat` and forwards each call to
  core over the run's channel, under the run's grants. The run waits
  for the answer at most 300 s, and no longer than the run has left;
  core's own call to the model has its fixed 300 s bound. A call that
  answers in time gives back what it reserved and did not use; a call
  that failed, or that the run stopped waiting for, keeps its
  reservation spent; a call that never started gives back its whole
  reservation; a model answer with no usage figures keeps its whole
  hold, the prompt's tokens beside the ask, and gives nothing back. The
  whole call is held before it is sent: the prompt's
  tokens (its bytes over three, rounded up) beside the token ask, and a
  call that is more than the run has left is refused with `budget` and
  sends nothing and reserves nothing, and a token ask over 16384 is
  refused too. Core answers it with the instance's own model and key,
  which never travel on the channel. A prompt is at most 64 messages
  of 1 MiB together; a call refused by these rules sends nothing and
  spends nothing (#3298).
- `tehas plugin --json` now shows the vetted serial of the adapter: the serial of the signed vetted list the host accepted when it has an entry for the adapter and the commit the release pins; before that, the `list_serial` of the default entry for the adapter and the commit the release pins; null when neither does. The row matches by plugin and the pinned commit, never by repository, and no accepted signed list is read on this path yet (#3345).
- A manual session (`tehas dev`) works again on an instance that names
  an upstream: it no longer stops with "GH_TOKEN is not set" after the
  session's token was minted through the upstream. `tehas dev` and
  `tehas plan` now take their session's token pair through one owner,
  which asks the App nothing when an upstream is named (#4373).
- `tehas start` reads the issue it approves through the tickets port instead of running `gh api` of its own: the read asks as the poll's reads do. On the plain path it is a few calls each held to 20 seconds (75 seconds or more in all when GitHub hangs); where the instance has an adapter host it asks the operator's host as the poll does, with each call held to that host's own limit for one request, 20 seconds by default. It takes the operator's road only where the adapter host is installed and on; elsewhere it reads GitHub directly whatever the drop in names. The adapter host's socket directory comes from `TEHAS_ADAPTER_SOCK_DIR` or, when the environment names none, from the drop in the plugin part leaves for the dispatcher's unit under `~/.config/systemd/user`; where that drop in is there and names no usable directory the command names the file and records nothing, and a host that has neither reads GitHub directly, as the poll does. Where the read has no site, the command names that and records nothing, instead of asking GitHub another way. A read whose request may have gone out and timed out says plainly that it timed out; only a read known not to have gone out says it was not sent. The answers, the exit statuses and the words for an issue that is not there, closed or a pull request are as before (tehas-app/tehas-factory#4373).
- A blessed id counts only as the code host's answer for the repository
  the vetted entry names. The seam that answers whether a plugin is
  blessed now takes the code host's answer for a repository in place of
  a bare id. Its one constructor takes the numeric repository id the
  code host answers as `id`, a JSON integer, and a `node_id` is not
  read. It ties the id to the repository asked and to the code host's
  own `full_name` for it, byte for byte; the gate call site carries
  the duty that the answer is its own read of the code host. A case is
  built only through the seam and cannot be changed after it. A
  vetted entry names its repository as the code host answers it: an
  answer for another name, a renamed repository's new name or another
  case is refused, naming both spellings. A plugin is blessed only when
  every entry the host holds of it carries the mark and names the
  repository the answer was asked for, and the release's blessed list
  names the id the code host answered. An entry naming one repository
  with the id of another is not blessed, an answer that is not whole is
  refused, naming the field, an answer in which any object names a key
  twice is refused, naming the key, and a host that cannot ask the code
  host blesses nobody. Part of tehas-app/tehas-factory#4497.

Nothing to do for adopters: no setting changes and no command changes.
- `tehas setup` takes the adapter host's upstream: `--upstream <url>` with `--upstream-spki "<pins>"`, `--upstream-cert <path>` and `--upstream-cert-key <path>`, or `--upstream direct` for none. Each value is checked by the rule its setting holds, the four lines are written to `instance.env`, and setup prints the `sudo <root-owned copy>/bootstrap.sh plugins <user> --repo <owner/name> ...` run that carries them onto the adapter host's unit, the same form `install.sh` prints. The two paths are checked as paths only and the files behind them are never opened: root owns them and setup runs as the person.
- The engine workflow only builds and checks pull requests. The separate
  engine release, its tag and its environment are gone, and the repository
  settings check no longer asks for them.
- With an upstream named, the factory now stamps every port call it sends there: the call carries the caller's permission bound and the addresses the factory resolved for the upstream's name, and it carries no token. A call made upstream never asks the GitHub App for a mint, even when the App's id and key are in place. A call whose upstream name resolves to no address is held, and is never sent by the direct path. The cycle's and the gh shim's tokens are minted through the upstream when one is named; on the direct path every token is still minted through the GitHub App, where the app id and key settings stay required.
- The adapter host has gained the ability to answer a cycle's mint through an upstream: where the instance names one, the host can ask the upstream's mint route through the same client the stamped calls use, and hands back the token and its expiry only after checking the answer key by key. The factory's own calls now ask the host for that mint: with an upstream named the cycle's code-host token, the token of the host's gh and git through the shim, the ids of `tehas ids record` and the project pin of `tehas setup` are minted through the upstream, and the App is asked nothing on that path. The minted token never enters a line the host writes.
- A vetted entry may now name a pre-release version. A tag like `v1.0.0-rc.6` or `v1.0.0-beta.4` reads, and its entry stands beside a release entry. Nothing else widens: no other pre-release word, no second suffix, no build metadata and no `v` on a version. A pre-release sorts below its release, beta below rc, and its number compares as a number. The minor bump rule measures a pre-release against the highest taken release on its whole line, so a new commit cannot widen grants through the gap below a taken release on that line.
- With `TEHAS_ADAPTER_UPSTREAM` naming an upstream, `tehasbot
  github-token` with no flag is answered with the cycle's mint through
  the adapter host: it gives the cycle's token, the one `--cycle`
  gives, and its line names it as the cycle's token. `tehas plan` and
  `tehas dev` take the session's mint alone on that path and ask the
  GitHub App nothing. The asks the GitHub App answers alone (`--access`
  and `--release`, which it mints, `--login`, which reads the App's
  login, and `--check`, which checks what a token reaches and mints
  nothing) still refuse with a named reason: the App is asked on the
  direct path only, and the release read gets nothing through the
  upstream. A refused renewal leaves a
  still valid kept token in place until a good renewal replaces it, a
  kept refusal time ahead of the clock or one that does not parse is
  no recent failure, and a cause the host gives prints only in the
  host's fixed words. The push words of `tehas update --check` name
  the path the cycle token is asked along and say what to run there.
  Without the setting everything works as before. (#4421)
- Every member of a release tarball fits the tar header's name field for tags up to the length of v2.10.10-beta.10, and is a regular file or a directory.
- With an upstream named the load needs no `TEHAS_GITHUB_APP_ID`: the
  factory's tokens come through the adapter host. A `TEHAS_BOT_LOGIN`
  line of instance.env is then read, not refused: its value must be
  `<slug>[bot]`, and it gives the bot's and the millwright's login in
  place of `state/github/login`. A malformed value stops every command
  with 78, naming the setting and never echoing the value. `tehas setup`
  with the four upstream options skips the GitHub App step: it asks no
  App question and makes no App. `tehas api --json` lists
  `adapter-upstream-login` last in `features`.
- With an upstream named and no `TEHAS_BOT_LOGIN` line,
  `state/github/login` answers only when it holds a login of the form
  `<slug>[bot]`. Every load then says on stderr that the factory acts as
  that App era login until its manager writes the line, and a file login
  of another shape gives the factory no bot, which the load says once
  too, naming the setting and the file and never the value.
- `tehas setup` on the upstream path drops every credential source of the
  person's from the run (gh tokens, host and config directory, the askpass
  programs, git's environment-level helpers and config, git's file config
  and the ssh agent, with no prompt left open) and gives its gh and git
  only the factory's shim, so both fail closed without the token minted
  through the upstream; a run that finds no shim installed stops, naming
  the missing file. git answers no 401 with the person's netrc login (the
  run names the empty `/dev/null` as the netrc and a HOME of the run's
  own), and gh gets an empty config directory
  of the run's own under `state/gh-config`. Neither the run nor the
  first install of `install.sh` makes labels there, and each says the skip:
  with an upstream named this release leaves the labels out, and industry
  create and upgrade make them. An upstream
  run that finds an App configured before sweeps that App's cached token,
  expiry and installation from the app, access, release, cycle and session
  places, and keeps every login file.
- `console ids record` with an upstream named ends with its own status
  75 when no token could be minted through it: the same command may
  pass once the mint host answers. The first install of `install.sh`
  goes on for that status alone and says so: the ids of the accounts
  come with the first update, which records them, and until then no
  label, tick, answer or comment counts from any account. Every other
  failure of the record still stops the install with 78, and so does a
  refused mint on an installed factory, whose mint host should answer.
  With no upstream, or `direct`, a login that does not resolve still
  stops the install with 78.
- With an upstream named and no adapter host answering yet, `tehas setup`
  says so in one line and goes on: the project pin and the ids of the
  accounts wait for the first `tehas update`. On the upstream path the
  update records the project pin first, asking GitHub for it only when
  none is on record, and then the ids, one mint serving both, so a pin
  that cannot be read stops it before any id is written. An update that
  gets no token minted moves nothing and stops with 78 in a line naming
  the mint: no adapter host answers (bring the adapter host up, or drop
  the upstream setting), or the mint was refused (fix what the refusal
  names, then run the update again). `bootstrap.sh plugins` writes,
  beside the credential file, `~/.config/tehas/adapter-sock.env` holding
  the adapter host's socket directory (one file per login user), and the
  host's `env.sh` exports it, so a person's commands mint through that
  socket too. `tehas setup` sets `TEHAS_FIRST_INSTALL` for both of its
  `install.sh` runs: a record that could not mint through the upstream
  goes on as on a first install.
- With an upstream named, the one network ask `install.sh` makes for the
  default branch runs with `HOME` at the run's own directory and a clean
  environment: no netrc, gitconfig, askpass program or ssh agent of the
  person's reaches it, on every path that runs `install.sh`, `tehas
  update` included. When that home does not stand yet the ask is skipped
  with a `WARN` to set `TEHAS_BRANCH`. `tehas setup --upstream direct`
  takes the three upstream companion lines out of `instance.env` and
  says each one as it goes.
- A first install now runs a short checked script instead of a loose installer:
  `curl -fsSL https://raw.githubusercontent.com/tehas-app/tehas-factory/main/host/release/get | sudo sh -s -- <user>`.
  `host/release/get` downloads the release, checks the tarball against its
  `.sha256` and its minisign signature with the key held in the script (the
  same key as `host/release/minisign.pub`, kept equal by
  `test/release_install_test.sh`), and only then extracts the release's own
  installer from the checked tarball and runs it with `--from`. Releases from
  v2.1.0-beta.3 publish only the tarball, its `.sha256` and its `.minisig`,
  so the old address `releases/latest/download/install` no longer serves.
- A host that will not pipe a script can check a release by hand: take the
  three files with `gh release download <tag> -R tehas-app/tehas-factory
  --pattern 'tehas-*'` or with curl, run `sha256sum -c` and `minisign -Vm`
  with the key of `host/release/minisign.pub` (id `FE1F47199BDF1A8A`),
  extract the one member `host/release/install` from the checked tarball and
  run `sudo sh install --from . --version <tag> <user>`. The commands to
  copy are in the manual, at Releases, "The installer".
- The key block rule runs before secret values are hidden, in the console mask, the mask of a log's lines and the MCP server's mask, its events answer included. A secret value of several lines counts as one value per line toward the most the MCP server takes, and a server given more does not start.
- The mask of a log's lines judges a line the mask marked by its mark, and keeps the plain lines after it. The start of an entry's text in the console is cut at the end of a line.
- A name given to the mask with `--private` that holds `*`, `[` or `]` is refused, and the command stops.
- A private key printed over several entries of the console is masked in each of them: while its header is written without its footer, the console writes each line shaped as a key's body as `***`.
- A text masked again keeps a private key's header and footer as the first mask wrote them.
- A name given to the mask with `--private` that is a piece of a private key's header or footer line is refused, and the command stops.
- An open private key keeps its type until its own footer: a header of any type opens a key of its words, a footer closes only the last open key of its own words, a key of its own type opened inside it closes with its own footer, and the lines read while a key is open are hidden as one text before the lines shaped as a key's body are written.
- The console writer, the reader that seeds itself from a written file and the MCP server's events answer now judge the lines of an open key by one rule: a footer counts only at the start of its own text's line, a key that stands open ages out 2048 lines after the latest header so the events answer speaks again past it, and the file lines the mask never reads, the clip's `[...]` line and the status lines among them, are counted too.
- A plugin run's `git.*` calls now charge the bytes of their answers to
  the run's read pool, the same pool its `fs.*` reads spend from. An
  answer the pool cannot hold answers `budget` and fails that call, not
  the run: its data is dropped, nothing reaches the plugin, and the run
  goes on and may make further calls. An answer that is refused before
  the port is asked charges nothing.
- Every read of a plugin context, `Ctx::read` included, now refuses a
  viewer login that is empty, is past 64 characters, or holds a control
  character. `Ctx::read` held the length bound before but read a
  control character, and a serde read held no bound at all: it built a
  viewer from any text. The `viewer.login` rule of the ctx schema says
  the same, and the serialized form is unchanged
  (tehas-app/tehas-factory#4768).
- The plugin API now holds the rules of the signed-in login for a
  pressed run (tehas-app/tehas-factory#3344): a `viewer` carries the
  checked session's login and no more, a run that has one is left with
  no `keep` and no `model` in its grants and with no `keep`, `record`,
  `issue:*`, `model:`, `http` or `net:` words in a grants line, and its
  result is never the shared output other people see. A viewer's login
  is now private and read through `Viewer::login()` (it was a public
  field in the 2.1 betas). Reading a ctx now refuses a `viewer` on any
  trigger but a press. Nothing else is wired into a run yet: the press
  runner takes these up when it is built.
- Security: a plugin that cannot answer never lets work past its gate.
  The operator gains a door: it listens on the socket given on its
  standard input, checks with the kernel who connects before it reads
  the ask, takes the run's place from its own cap, and runs the
  component with the four ports it links, `fs`, `log`, `git` and
  `model`; the other two of the six the world imports, `wasm` and
  `run`, are stand ins that refuse by name. Only the instance's login user,
  holding the instance's group, gets a run. The answer comes back keyed
  to its ask, so a reply left by an earlier ask never reads as this
  ask's answer. A gate asks the door one way and reads the ending the
  same way everywhere: every ending other than an answer that came back
  and says `allow` holds the act, whatever the grant's policy, and the
  held line says the reason. A core or an operator that dies before an
  answer, or halfway through one, leaves no answer on the channel: the
  call is cut and reads unavailable, and nothing of what came is read as
  an answer (part 1.2, decisions 30 and 32, #3300). The operator's unit
  starts the door mode now, with a start limit: a crash of the door is
  restarted by systemd, and a crash loop stays stopped. Until a host
  gives the door its socket on standard input the door stops on that
  setting and the unit stays down. The door is still off by default: no
  host program asks it yet. When systemd gives up restarting the
  operator, `tehasbot health` raises the crash loop as a host message of
  level alert and says core runs on; the message goes when the unit is
  out of the loop. The alert names each issue the gates hold for want of
  an answer, once each and in the order first held, when the holder
  wiring fills the tracker: the tracker is kept where the hold is
  decided, and no host program asks the door yet, so until that wiring
  lands the alert says core runs on and names no issue.
- `tehas update` now fetches the signed vetted list of our own plugins,
  `plugins.json` and its signature, from the newest release of each
  signing repository the release's `api/plugins-signers` names. A
  candidate takes the stored list's place only when it parses, the
  signature check answers for it, and its serial is not below the stored
  one; anything else is discarded and said, the last known good stays,
  and the update is never held by it. The listing and the approval
  question read the stored list, and the release ships its own
  `api/plugins-signers`, naming tehas-app/tehas-plugins (#3302).
- A release no longer holds plugins off: `TEHAS_PLUGIN=on` turns the
  feature on. `tehas update` fetches and checks each pinned plugin and
  restarts the gate, `tehas plugin` answers with the states it left, the
  three verbs that need the feature run, and install.sh installs the
  plugin gate and its unit with the switch on. With it off nothing
  changed: the list still answers and the other verbs say to set
  `TEHAS_PLUGIN=on`. Health and `tehas status` no longer say a lab build
  that names plugins is still being built; a lab host needs no test
  variable for plugins.
- The proofs of the release gate now run last: the `proofs` job needs every
  other job of the run, so a quicker failure is reported before any proof
  minute is spent (tehas-app/tehas-factory#4358).

- Tagging a release candidate or a final now always runs the Kani proofs and
  the property tests at their larger number, on a release gate run: the tag
  task refuses `--no-verify` and `--local-gate` for those, and exits 64
  before it calls GitHub or writes anything. An alpha and a beta keep both
  options (tehas-app/tehas-factory#4358).
- A first install now enables the core units even when tehas labels refuses: the dispatch timer and path start, and only the labels are left owed, which tehas update makes (tehas-app/tehas-factory#4374).
- The update's list of settings that are still being built now reads every
  line of instance.env the way the settings load reads it: the load runs the
  file as shell, and the list now decides each line from the values that
  shell left. A line whose value is empty once its comment and its quotes
  are off, like `TEHAS_ADAPTER_EGRESS_DENY= # none`, loads quietly and is no
  longer listed as a setting that is set (tehas-app/tehas-factory#4666).
- The vetted reader's release rules gained a model law over three
  patches on one line: the memory laws now walk every sequence of lists
  on a line that holds `1.2.0`, `1.2.1` and `1.2.2`, which pins the
  minor bump rule to its strict reading (the entry is measured against
  the highest taken release below it on the line, not against every one
  and not against their union), and a companion law pins that a refused
  or only seen row below never counts. The words of the vetted list and
  signers gate files, the reader's docs and the manual now say what the
  reader does: an entry the rules refuse is still seen, repositories and
  revocations compare ASCII case folded, the reader rather than a host
  today trusts the signature and reads the signers file, an approved pin
  is one that passes the release rules and is the commit `which_entry`
  would pick, and the release refusal of a pin names all four of its
  causes (tehas-app/tehas-factory#4712).
- The release rules now read the order in which a host takes releases.
  A release is measured only when it is first taken, so a taken release
  stays runnable when a lower patch that asks less is taken later. The
  mirror of the minor bump rule holds too: an entry being taken may not
  ask a grant that the lowest release the host took above it on the same
  line did not ask, so no release gains a grant on the line until a
  minor bump. A revoked release stops running whatever order the lists
  came in, and a refused row never bounds the releases beside it
  (tehas-app/tehas-factory#4712).
- The view output's files keys now say their form in the schema and
  the manual: each key is a file's name relative to the run's out
  folder, with no leading / and no /out/ prefix, so a driver's
  /out/host.json is read by the view as files["host.json"]
  (tehas-app/tehas-factory#4757).
- The wizard's chat is gone: 2.1 drops industry's ticket wizard, so `wizard` names no chat of a plugin's skill, and no skills listing names it. `tehas plugin skills --chat wizard` is a bad argument (64) that says the chat is gone. A skill that still lists `wizard` in its `chats` is not refused: `tehas update` keeps the plugin ready, the name is ignored, and `tehas plugin check` says so in a `note:` line. Both the answer and the tolerance are deprecated for removal in v3.0 (tehas-app/tehas-factory#4886).
- Core now keeps the day of model tokens for each plugin in its own
  book, answers a run's model or git call `not-granted` when the run
  holds no such grant and `budget` when its tokens, the core's tally or
  the plugin's day will not carry it, and cuts a peer that sends frames
  too slowly or too many of them. No host program serves a plugin
  socket this way yet; the switch stays off. Part of #3298.
- Core refuses a git answer past the run's 256 MiB read pool with
  `budget`, and a chat the core's served end refuses before the model,
  as `not-granted` or `budget`, spends none of the run's tokens on the
  operator's side.
- Five fuzz targets cover the plugin path, its readers and the day book:
  `door_ask` feeds the service door's ask reader arbitrary frames, and every
  ask it accepts has to write back as the same ask; `fs_open` builds one fixed
  tree of files, links, a fifo, a socket and a hardlink, and its bytes choose
  one `fs` port call at a decoded path: a read, a stat, a list, a recursive
  list, a write, a remove or the link question, with the sentinel outside the
  root kept out of every answer and never written nor removed; `run_clean`
  decodes a tree inside a run directory and cleans it, so a cleaning that
  loops, or that touches what stands outside the run, fails; `door_serve`
  drives the core's served end of a run's socket with the bytes a peer could
  send, its first byte choosing the run's grants; `day_book` feeds the core's
  day of model tokens a sequence of reserves, settles, clock steps and
  reopens. Each target also runs as fixed corpus tests in the gate. Part of
  #3298.
- Where the instance has an adapter host, a poll now runs no `gh` at all:
  the auto finish reads the issue of a cycle that died on GitHub's side
  through the tickets port, as the start's approval read does, and the
  settling of a 1.x journal row reads the site's marks for a label row and
  the site's notes for a comment row. The poll's record counts these reads
  with its other calls, over a reconnect of the site as over one
  connection. A row of a kind the ports do not answer is left for a person
  with the words it always had. Where the poll runs `gh` on the host, as an
  instance without an adapter host does, nothing changes (#4373).
- Where the site is the operator's, the refresh of a pull request now
  asks the operator's site for its work instead of running `gh`: the
  list of pull requests marked `tehas:refreshing`, the label events of
  those pull requests and of an issue whose last start predates a newer
  label, and the pull request a refresh request names. A poll on such a
  host now runs no `gh` at all, and its record counts these reads among
  the site calls, as it counts the others.
- A malformed `TEHAS_PLUGIN_ORIGINS_<NAME>` line is now refused by its own
  rule and named as malformed before the adapter-egress refusal
  (tehas-app/tehas-factory#4723).
- Pins of the upstream's server key set while no upstream is named now
  stop every command with exit 78, naming both settings: the load stops
  on `TEHAS_ADAPTER_UPSTREAM_SPKI` while `TEHAS_ADAPTER_UPSTREAM` is
  unset, empty or `direct`, before the certificate pair is asked
  (tehas-app/tehas-factory#4723).
- The contract now names the path shape its rule refuses for
  `TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`:
  each `/` part is one or more ASCII letters, digits, dots, dashes and
  underscores, and the value holds no `..` anywhere, so a path with a
  space, an empty part, a double slash or a bare `/` is refused
  (tehas-app/tehas-factory#4723).
- A vetted list at the accepted serial is now refused when its bytes differ from the accepted list: one serial signed over two lists is the double signing the floor of 4.1 refuses, and the refusal `SerialEqualBytesDiffer` names the equal serial and both digests (#4792).
- The auto-approval gate holds the same rule as the accept gate: a candidate at the accepted serial whose bytes differ from the accepted list is refused there too, with the same `SerialEqualBytesDiffer` refusal naming the serial and both digests, so one serial never auto-approves a pin from bytes the accept rule would discard (#4792).
- The narrow view a plugin reads is readable by its owner and the
  operator's group and by no one else, and every mode of it is set after
  the whole view is written.
- Core refuses a view root that is not a setgid directory closed to
  others: bootstrap makes it. A view made before this change is made
  again.
- The contract's adapter-upstream lead and the upstream comment of the
  example settings file now say what the adapter host sends, now that
  the unit hands the four upstream settings over to it: with an
  upstream named the host sends, through that upstream and over the
  pinned mutual TLS, the requests its adapters make and the token mint
  the factory asks for; with `direct` it sends nothing to an upstream
  (tehas-app/tehas-factory#4851).
- The engine pin docs say what is true today: the pinned bytes live as assets
  of the pinned release, and no workflow can make new attested ones until
  tehas-app/tehas-factory#4734 lands a publish path.
- `tehas dispatch --once` runs one poll and exits: the same pass as a
  plain `tehas dispatch`, under the name a release's control run asks the
  dispatcher by. The pass keeps the plain poll's rules and statuses, and
  a pass that finds the operator's adapter host down, silent or
  unreadable stops with 78 before it writes anything, on the upstream
  path as on the direct one. Part of #4441.
- The five commands of `tehas plugin` and the two `tehas setup` flags that keep the GitHub App's client id and secret have frozen in 2.1: they are lines of the public surface list now, kept for all of 2.x, and a later release adds to them and renames none. `tehas plugin check <dir> --json` answers under `api/plugin-check.schema.json`, the shape of its answer from now on (#4528).
- The adapter's hostile kit: an end-to-end harness in the adapter crate
  that runs a caller, the served adapter host, the gate, the real egress
  client and a scripted fake supplier in one process, and the attack
  families driven through it. Redirects off the grant, hostile answers,
  GraphQL bodies, token lifetimes, impersonated upstreams, frame
  refusals, the Idempotency-Key the factory never sends, HTTP/2 bytes,
  proxy variables and cross-instance reuse each answer to the fake's own
  record of every byte.
- The 1.x plugin context schema and the 1.x hook verdict schema are gone from `api/`, with their samples: the shapes are no longer part of the published plugin standard of 2.1. Nothing in 2.x writes the context, and the 2.x run path has no hook, no tar reader and no `/out` verdict. The gate's own reader of the verdict keeps its shape laws beside its code. (#4528)
- A run's `/out` and `/work` now hold 1 GiB together: a write that would
  cross the run's total is refused with `too-large` before anything is
  made, the bytes written before it stand, and the run goes on.
- Run directories a killed or crashed run left standing are swept away
  when the operator's door starts. A directory the sweep cannot take is
  reported where it stands and never stops the door from starting.
- With an upstream named, every part of the factory now agrees on the bot it
  acts as. The preview chooser, a preview run and its verdicts, the push
  fault a cycle records and the dispatcher's push probe all answer the bot
  login the settings give, the line the manager writes in instance.env, and
  none of them reads the older login kept in
  state/github/login of its own accord. Without an upstream that file
  answers as before.
- A first `tehas setup` with an upstream named can now clone the product
  repository on a host that was set up by bootstrap.sh: the run carries the
  adapter host's socket directory, read from the file bootstrap.sh wrote,
  into the commands that ask the factory's gh for a token, so the clone's
  mint reaches the host instead of dying on the clone. A run with an
  assignee set likewise asks the factory once the gh shim stands, so a
  valid TEHAS_ASSIGNEE no longer stops a fresh upstream setup.
- A read only instance now checks every gh api ask for a field or a method in
  every shape they arrive, including one written joined to its flag, so such a
  call is held back and named like any other write.
- A GET that a field word hands over, and a GET beside a graphql ask or a
  mutation text, is still held back as a write.
- A container gh api ask that carries a long flag the rule cannot read is
  held back as a write too.
- The word graphql speaks against a GET only as the ask itself: carried as the
  value of the filter, the template or the age it says nothing, and a field or
  method word beside it decides the call.
- A container gh api graphql ask whose query comes from an input flag, from
  standard input or from a field value beginning with an at sign is held
  back as a write, as the check cannot read it; only a query given plain
  that names no mutation answers as a read.
- A query that is assigned twice is read by the check only as the
  assignment that stands last: a final assignment that begins with an at
  sign, that is a bare dash, or that arrived through the variable flag,
  holds the ask back as a write. A long word the check could not account
  for holds back every grant, the GET and the graphql reads included.
- The host now holds back container api asks that name a change operation
  or carry a flag the rule cannot read, whatever order the words arrive
  in. A method word standing ahead of the ask no longer hides a change,
  and an api ask carrying a long flag the rule cannot read, an
  abbreviation of a known flag included, decides as a write instead of
  reading.
- A read-only host now answers api asks that only shape their answer (a
  filter, a template, an age, paging, headers, silence), while any flag
  the rule cannot read stays held back.
- The word graphql speaks as the ask itself only where the call carries it
  as its own word: as the value of the filter, the template or the age it
  says nothing, and a field or method word beside it decides the call.
- A graphql ask now reads only when the host can read its document: a
  query given plain after its flag word that names no mutation. A
  document carried by an input flag, asked for from a file with an at
  sign or from standard input with a bare dash is text the rule cannot
  read, and such an ask is held back as a write. The variable flag
  carries no document at all, so what stands behind it is no query.
- An ask that assigns its query twice is read by the host only as the
  assignment that stands last, and an assignment through the variable flag
  holds the ask back as a write in every form it joins, the value written
  joined to the flag itself included.
- `bootstrap.sh plugins` now makes the operator's view directory setgid
  (mode 2750), so what the login user writes there takes the operator's
  group and the operator can read the views without any group membership
  change. The mode 2750, owned by the login user with group `tehas-op-<id>`,
  is exactly the view root core accepts: core refuses one that is not
  setgid, that has group write or any bit for others, that is a link, or
  that is missing. What already stood in the view before a run keeps its
  old group until core writes the view again (tehas-app/tehas-factory#4807).
- The upstream gate now holds every stamp to the instance that formed it:
  a call whose stamp carries a request id the gate did not form for that
  instance, or no longer holds, goes no further and is told back as an
  unformed upstream request. Genuine calls of an instance answer as
  before.

### Held back

- parallel-cli 1.1.0 is out, a new major version. `host/versions.env` keeps 0.11.4: the move is a person's call.

### Adopter action

Before the plugin adapter is used, run `sudo ./bootstrap.sh root <user>` again (or `sudo ./bootstrap.sh plugins <user>`), from root's own copy of the platform at the version the host runs.

A 2.x plugin whose skill files have no frontmatter is refused at `tehas update` until each file opens with one that has a `description`. Give it `chats` too, or the skill shows in no chat; `host/docs/plugins.md`, "A skill's file", shows the form.

- A host that shares its GitHub rate limit with other tools should expect 5 reads for each idle poll, not 1: 6 with `TEHAS_ISSUE_TYPES` or `TEHAS_BRANCH_CHECK` set, and 7 with both. `TEHAS_POLL_BUDGET` needs no change: it counts time and writes, not reads.

- After updating, run `bootstrap.sh user` as the tehas user: the pin of
  the pi lockfile moved. Until then `bootstrap.sh check` says the pi tree
  is not the pinned tree; after it, `bootstrap.sh check` reports the tree
  pinned.

If `tehas status` shows a pause by `tehas update` after updating, run `tehas resume` when the host should work. A hold written by an update from before this release names no owner and stands until you do.

If a host says `state/github/login cannot be read`, make it a plain file
holding the bot's login, or remove it, and run `tehas update`.

- A reader of `running[].since` should accept null.

The `architecture` CI job reads the stamp pinned in `.tehas/tehas.toml`
and the check library vendored at `.tehas/checks/rust.toml`, so it needs
no network. A stamp update comes by pull request that takes the vendored
library and the pointer's pins from the new stamp; nothing else changed.

If your instance's `sandbox.Dockerfile` runs `docker`, install the Docker client there; otherwise nothing, as the next `tehas update` rebuilds the image.

Third-party and own plugins still shipping a `plugin: 1` manifest are refused until their manifest carries the 2.2 fields; `tehas plugin check <dir>` names each rule a manifest breaks.

To keep children compiling from TypeScript, set `PI_ENSEMBLE_CHILD_EXTENSION_LOAD=source` in the instance settings. If your instance sets `PI_RUKAS_FOLLOW` itself, move it to the 0.16 line or to a pi-rukas commit v0.16.11 or later: a too-old pi-rukas has no bundles, and the base build stops on it. Otherwise nothing, as the next `tehas update` rebuilds the image.

A release no longer ships the program `tehas-plugin`, and `tehasbot plugin` is no command any more. Remove any line of `TEHAS_PLUGIN_LIMITS` or `TEHAS_PLUGIN_MODEL_DAY` from `instance.env`; nothing reads them.

None. An instance sets none of these lines.

A program that reads `versions.rukas` of `tehas status --json`, `checks.rukas` of the health file or `rukas` of `factory_status` reads `versions.harness`, `checks.harness` or `harness` instead: `image` there is `commit`, `imageVersion` is `version`, `targetVersion` is `latest`, and the image's name is the new `image`. The rest of `checks.rukas` is under `checks.harness.detail`, which is not contract.

None. Nothing writes the field yet.

None. Keep `TEHAS_ADAPTER` off, or leave the line out.

Point a link or bookmark to `/floor` at `/`.

Run `tehas setup` again to record the repository's id. Until it is
recorded, writes are not pinned.

None for a plugin that names no `tehas` need. A plugin that names one runs only on a home whose `docs/version.txt` names a release, as `install.sh` writes it.

An instance whose `instance.env` sets its own `PI_RUKAS_FOLLOW` to a line before 0.17 (for example `release:0.16`) must move it to `release:1.0`, or remove it to follow the line of `versions.env`. A pi-rukas before 0.17 has no `work-classic`, so every classic cycle on it is refused with 78. Run `tehas update` so the sandbox image is rebuilt on pi-rukas 1.0.

Take out any `TEHAS_ADAPTER` line that holds a value and leave the setting unset: a line of any value, `on`, `off`, `1` and `0` among them, now stops every command with 78. `tehas github writes` prints its report in 2.1 as in 2.0. Move off it before the release that takes the built in GitHub code out of the core: that release refuses it with 1 and a reason in plain words.

None for a host that installs a release. A release built by hand, with
`scripts/build-programs.sh`, needs musl-tools.
An install from a checkout builds the MCP server static too, so it needs
musl-tools as well: without musl-gcc, `install.sh` now stops before it
builds, with one line that says to install musl-tools, and installs
nothing. `bootstrap.sh` installs musl-tools.

If you write a plugin, its view talks to tehas only over its port: it cannot fetch, post a form, open a popup or keep a cookie or storage of its own origin. Move any of that to the port before you update.

A view's files and the kit are now read without a sign-in at their version's path, and a view with no version's files at their plain path, by anyone who has the address. A view names its own files by relative URLs: once a view has a version, a root path such as `/app.js` needs a sign-in, which an opaque frame cannot send, so it does not load in the dock or in a tab of its own (`open: "page"`). Keep nothing in a view's files that only people with access to the factory's repository may see; send such data to the view over its port.

`TEHAS_PLUGIN=on` still stops every command with 78, now saying `TEHAS_PLUGIN is on and this release does not turn plugins on: set it to off or take the line out`. A line of one of the feature's six own settings (`TEHAS_PLUGINS`, `TEHAS_PLUGINS_MAX`, `TEHAS_PLUGINS_OFF`, `TEHAS_PLUGIN_GRANTS_<NAME>`, `TEHAS_PLUGIN_ACCESS` and `TEHAS_PLUGIN_GATE_ADDR`) no longer stops a command for its feature: each is checked by its rule and against the others, and otherwise does nothing, so fix or remove a malformed one. `TEHAS_PLUGIN_ORIGINS_<NAME>` belongs to `adapter-egress`, which is still being built, and a line of it still stops every command with 78. A release installs the adapter host. The dispatcher, the cycle supervisor, the MCP server and the plugins' gate take it only where it is installed and the host's own units give them its socket directory; this release's units give none, so they read GitHub directly, as in 2.0. A later release's units name that directory; until then there is nothing to set. A program reading `tehas api --json` finds `plugins` and `adapter` in `features` and `flags.adapter` set to `true`.

A plugin file past one of the caps is refused when it is vetted, a
vendored library among them, and the refusal names the cap. Split the
file, or trim what it bundles, until it fits; a raise of a cap goes with
tehas-app/tehas-factory#4537. A plugin that builds code from a string
at run time, with `Function`, `eval` or the like, now fails where it
does so: ship that code as written in the module instead. Vetting
takes only a string literal as what `import()` imports, as before. The
engine's loader now also refuses, when it loads a module, an `import()`
of anything but a string literal or a template literal with no
substitution. Write each specifier as a string literal. Code that
never compiles a string runs as before, with two changes: in strict
code an assignment to a function's `constructor`, or to `Function` or
`eval`, now throws a `TypeError`, because those slots are locked; and
`toString` of the function constructors and of `eval` gives the text
of the function that throws.

Plugin authors: a view page's own address, and so `location.pathname`,
now starts `/_v/<version>/`; code that reads the path must allow for that
prefix. Reference a view's own files with relative URLs (`app.js`,
`./style.css`) to have them served under the version. Once a view has
a version, a root path such as `/app.js` needs a session and does not
load in a view's opaque frame, in the dock or in a tab of its own, so a
view uses relative URLs.

If you write an adapter, check its route table before you release it. A route of kind `graphql` must name an operation of `dist/operations.json`, of the route's type. No operation name, port method or intent field may be given twice, and no route may declare a variable twice. Fix the table and the list until `tehas plugin check` accepts them: `tehas plugin review` and `tehas update` refuse them otherwise.

Run `sudo ./bootstrap.sh plugins <user>` again. The callers reach the adapter host once the user manager of `<user>` has the group `tehas-<id>`, after a reboot or with no program of `<user>` left running and a new login, and after `systemctl --user daemon-reload` and a restart of `tehas-dispatch.service`, `tehas-mcp.service`, `tehas-plugin-gate.service` and each running `tehas-cycle@` instance as `<user>`.

Run `sudo ./bootstrap.sh plugins <user>` again, so the adapter host unit stops for good on 243 instead of restarting.

None, unless bootstrap refuses an instance whose view is gone: if that instance is gone for good, clear its rule, units, `/var/lib/tehas/<id>`, group members, users, the programs and set group ID files that hold the group and last the record, keeping the emptied group, in the order `host/docs/bootstrap.md` gives, then run bootstrap again. A member of `tehas-<id>` added by hand, other than the login user, is taken out on the next run; to end its access then, end its user manager and sessions with `loginctl terminate-user <user>` and its cron and at jobs, or reboot, and remove any set group ID file of the group it made.

Run `sudo ./bootstrap.sh plugins <user> --repo <owner/name>`, with the instance's `TEHAS_REPO`, from root's own copy of the platform at the version the host runs. Only this first run needs `--repo`: a later run of `plugins` or `root` without it keeps the repository the unit carries, and one for a user whose instance has no such unit stops.

Run `sudo ./bootstrap.sh plugins <user>` again to write the new unit.

An instance that names an upstream needs its pins in
`TEHAS_ADAPTER_UPSTREAM_SPKI`, its client certificate in
`TEHAS_ADAPTER_UPSTREAM_CERT` and that certificate's key in
`TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, and still `TEHAS_GITHUB_APP_ID`.

`tehas update` and the installer need nothing. A script or tool that downloaded `install`, `tehas-front-<tag>-linux-x86_64`, `plugins-default`, `plugins-blessed` or the plugin engine as release assets takes them, from v2.1.0-beta.3, from the signed tarball instead, after checking its signature: `host/release/install`, `libexec/front/tehas-front`, `api/plugins-default`, `api/plugins-blessed` and `libexec/engine/engine.wasm` with `engine.wasm.wit`, each under `tehas-<tag>/`. A check of `install.minisig` or of the front's `.minisig` becomes the minisign check of the tarball, whose trusted comment is `tehas <tag> tehas-<tag>-linux-x86_64.tar.gz`.

- After updating, run `bootstrap.sh user` as the tehas user: the pinned
  Node, gh, Rust and codebase-memory-mcp moved, and so did the pi, ctx7
  and parallel-cli trees. Until it runs, `tehas update --check` says
  Dependencies: NOT OK. The update rebuilds the sandbox image, since its
  shellcheck and Playwright pins moved too.

A root `tehas.toml` that is not valid TOML is now refused whole, as is
a `[plugin]` table holding any key other than `left-out`: the file is
refused and the defaults are never read in its place. Nothing else to
do. The rules are read from a commit's own `tehas.toml` and hold for
the view and the core's git answers alike; no run reads them until the
run wiring lands.

A plugin's `/state` now holds at most 256 MiB in all, at most 10,000
files and directories in all, and nothing past 64 levels below
`/state`: a write past any of these answers `too-large` and leaves
nothing behind, so a plugin that keeps more than that between runs
must keep the rest of its files elsewhere. Past a bound every new
write answers `too-large` until the plugin removes files, which its
`keep` grant lets it do.

Nothing to do. Nothing changes on a host until the operator's run
wiring lands: neither end of the git channel is wired into a plugin run
yet.

Nothing to do. Nothing changes on a host until the operator's run
wiring lands: neither end of the model call is wired into a plugin
run yet.

To run on the upstream path, name the upstream and its three companions
in `instance.env` (or give them to `tehas setup`), and have the
factory's manager write the bot's login as a `TEHAS_BOT_LOGIN` line in
instance.env, of the form `<slug>[bot]`. Without that line, a
`state/github/login` of that same form answers, and every load says on
stderr that the factory acts as that login until the line is written; a
file login of another shape gives the factory no bot. A host whose
adapter drop ins were written before this release: run `sudo
bootstrap.sh plugins` again, so the person's commands find the adapter
host's socket.

To run a plugin, add `TEHAS_PLUGIN=on` to `instance.env` and follow the
Plugins page: pin it, read what it asks, grant it, then run `tehas
update`. Take out any `TEHAS_PLUGIN_ORIGINS_<NAME>` line: that setting
belongs to `adapter-egress`, which is still being built, and its lines
stop every command with 78.

A release candidate or a final can no longer be tagged with `--no-verify` or
`--local-gate`: run the release gate instead. The proofs wait for every other
job now, so a release that needs them wants a longer bound than the default:
`--gate-wait 180` covers the gate's 90 minutes and the proofs' 60.

Take `wizard` out of the `chats` of each skill your plugins carry: from v3.0 the name is refused.

An instance that holds a `TEHAS_ADAPTER_UPSTREAM_SPKI` line while
`TEHAS_ADAPTER_UPSTREAM` is unset, empty or `direct` must name the
upstream or take the pins line out: the four upstream lines go in or
out together.

A host set up before this release has its view at 0750: run
`sudo ./bootstrap.sh plugins <user>` once and the view becomes 2750.

## v2.1.0-rc.3 (2026-12-15)

The third release candidate of 2.1, for test hosts only. To move a test host
to it, run `tehas update --to v2.1.0-rc.3`, because a plain `tehas update`
passes over prereleases. The three units after v2.1.0-rc.2 change no
behaviour on a host: the manual now says what 2.1 does with an adapter
upstream, with the host token and with the bot's email, the tag procedure
refuses a changelog section too large to publish, and the contract says that
`tehas github writes` works in 2.1.

### Changes

- The manual now says what 2.1.0 does with the upstream, the host token and
  the bot email. The path through an adapter upstream is said, on every page
  that names an upstream, to be still being built, to do no work in this
  release, and that a factory that has to work names no upstream. The host's
  own token is as in 2.0: it asks nothing at the mint and GitHub gives it the
  permissions the installation holds, over every repository the App is
  installed on, so install the App only where the factory works; only the
  tokens given to containers are narrowed, to one repository and the
  container's own permissions. The bot's noreply address is a public address
  and is left out of the mask, while every other git email stays masked, in
  the export copy, in the MCP answers and in the health names. While a
  pending update record still names the `sandbox` step the dispatcher starts
  no cycle, so a host that built the sandbox image by hand, or put an older
  one back by its date tag, runs `tehas update --pending` after it, or no
  cycle starts (tehas-app/tehas-factory#5135, tehas-app/tehas-factory#5126).
- The tag procedure refuses a release whose changelog section is too large to
  publish, before it tags and in the dry run as well, naming the size, the
  limit and the section, and measuring the text by the same code that prints
  the notes. A prerelease whose page is what is new since the tag before it
  is not refused for a large Unreleased. The dry run now says that it checked
  neither the polyfills nor the pinned tools, which can still stop a real run
  (tehas-app/tehas-factory#5138, part of tehas-app/tehas-factory#5116).
- `tehas github writes` works in 2.1 as in 2.0, because the built in GitHub
  code stays in core. The frozen list, the exit table of the contract and the
  changelog said that it refuses from 2.1; they now say that it works, that
  it refuses with exit 1 from the release that takes that code out of core,
  and that its name goes in 3.0, as before. The section of v2.1.0-rc.2 also
  gives the right reason for moving an old `PI_RUKAS_FOLLOW` line
  (tehas-app/tehas-factory#5139, tehas-app/tehas-factory#5136).

### Known faults

Unchanged from v2.1.0-rc.2:

- A factory that names an adapter upstream does not work in this release: its
  adapter host may stop at its start, the release carries no route table for
  it, and the GitHub plugin refuses the read every poll makes. No work starts
  there (tehas-app/tehas-factory#5104, tehas-app/tehas-factory#5102,
  tehas-app/tehas-factory#5103).
- No release carries `tehas-operator` yet, the program that runs a plugin's
  hooks and modules, so no plugin runs its own code on a host. Its unit is
  installed and stays stopped. `tehas plugin test` finds the program only
  beside a build of the workspace (tehas-app/tehas-factory#3298).
- The changes list can still miss a change or stall in the corners that
  tehas-app/tehas-factory#5016 names. No part of the product reads it yet.

### Adopter action

- Nothing new for a host that ran v2.1.0-rc.2: these three units change no
  behaviour, no setting and no answer of any command. The adopter actions of
  v2.1.0-rc.2 stand.

## v2.1.0-rc.2 (2026-12-15)

The second release candidate of 2.1, for test hosts only. To move a test host
to it, run `tehas update --to v2.1.0-rc.2`, because a plain `tehas update`
passes over prereleases. It lets cycles start again where `tehas setup`
gave the host its git identity, makes a factory with no adapter upstream read
GitHub directly again, as in 2.0, and lets the installer run over a host that
has an instance from 2.0.

### Changes

- A cycle starts again on a host whose git identity is the bot's, as
  `tehas setup` writes it. In v2.1.0-rc.1 every cycle there stopped with 78
  before its container started, and the MCP server and `tehas export` stopped
  too: the mask refused the bot's address for its brackets. The public address
  of a bot is no private name and is left out. A model host named for a word
  of a key's header, such as `open` or `block`, stopped them the same way; that
  name is now left out of the mask too, so it stays readable in the logs
  (tehas-app/tehas-factory#5114).
- The host's own token is asked for as in 2.0, with no list of repositories or
  permissions. v2.1.0-rc.1 asked for one repository and a fixed list: an App
  that lacks one of them, as the one industry's setup makes, got no token, and
  a blocker in another private repository was not seen, so a blocked issue
  could start. The host's token reaches every repository the App is installed
  on, so install the App only where the factory works. The token of a cycle
  stays narrowed to the one repository. An App made with `tehas setup
  --new-app` now asks to read commit statuses, no longer to write them
  (tehas-app/tehas-factory#5113, tehas-app/tehas-factory#5118).
- While an update still has to build the sandbox image, the dispatcher starts
  no cycle and says so; it starts again by itself after the build. Cycles
  started in between were parked, as the image of 2.0 cannot run them. When
  the build failed, or the image was built by hand, run
  `tehas update --pending`: cycles start again when it has ended well
  (tehas-app/tehas-factory#5115).
- The plugins part of `bootstrap.sh` hands the adapter host to a factory only
  where the instance names an upstream. v2.1.0-rc.1 handed it to every factory
  the part ran for, and one with no upstream could no longer reach GitHub. A
  run takes out what an earlier run wrote (tehas-app/tehas-factory#5099).
- The installer no longer stops on a host that has an instance from 2.0 and no
  adapter host unit. It leaves that unit out and names the command that adds it
  (tehas-app/tehas-factory#5101).
- The plugin units are skipped, not failed, while the program they run is not
  installed. On a first install they used to meet their start limit, and the
  restart after the install was refused (tehas-app/tehas-factory#4663).
- The release installer stages under `/var/lib/tehas-install`, owned by root,
  and no longer under the temporary directory, where a second run on a host
  with an instance stopped with nothing placed. It checks that directory and
  every one above it before root writes there (tehas-app/tehas-factory#5015).
- The start gate asks the door only what it can run: a gated start hook must
  name a module the plugin's manifest lists under `wasm`, and the step sends
  those bytes with the grants the host gave for the pin. A hook whose entry is
  a script holds the start, with the reason said
  (tehas-app/tehas-factory#5020).
- An enabled, pinned plugin the gate cannot read holds the start and is named
  with the reason, and every plugin the gate passes over gets a line in the
  poll's log. A pin this host has not fetched yet holds nothing, where the
  record of the fetch and the plugin's repository both say so. A plugin whose
  manifest names no start hook holds nothing, ready or not. `tehas phase lift
  <issue>` clears a start on every path that holds it
  (tehas-app/tehas-factory#5020, tehas-app/tehas-factory#5033).
- GitHub's older node ids, base64 words with their padding, are read in the
  changes list, in the read of one change and in the blueprint edits
  (tehas-app/tehas-factory#5019).
- The changes list no longer passes over a comment of the same second as the
  last one read, and keeps its cursor while changes are still held back by the
  cap (tehas-app/tehas-factory#5016).
- A release ships the adapter component of the GitHub plugin's `v1.0.0-rc.10`
  in place of `v1.0.0-rc.9` (tehas-app/tehas-factory#5028).

### Known faults

- A factory that names an adapter upstream does not work in this release: its
  adapter host may stop at its start, the release carries no route table for
  it, and the GitHub plugin refuses the read every poll makes. No work starts
  there (tehas-app/tehas-factory#5104, tehas-app/tehas-factory#5102,
  tehas-app/tehas-factory#5103).
- No release carries `tehas-operator` yet, the program that runs a plugin's
  hooks and modules, so no plugin runs its own code on a host. Its unit is
  installed and stays stopped. `tehas plugin test` finds the program only
  beside a build of the workspace (tehas-app/tehas-factory#3298).
- The changes list can still miss a change or stall in the corners that
  tehas-app/tehas-factory#5016 names. No part of the product reads it yet.

### Adopter action

- Before an update from 2.0, take a `TEHAS_ADAPTER` line with any value, `off`
  and `0` too, out of `instance.env`. 2.0 took those two and 2.1 refuses them:
  the update says so and leaves the host on the release it runs.
- An instance whose `instance.env` sets its own `PI_RUKAS_FOLLOW` to a line
  before 0.17 must move it to `release:1.0`, or take the line out, before the
  update. With an older line the pi-rukas has no `work-classic`, so every
  classic cycle started on it is refused with 78.
- Do not name an adapter upstream for a factory that has to work. Through an
  industry of v2.1.0-rc.1 every create and every upgrade to 2.1 names one by
  itself and takes the App key away, so do not move a working factory to this
  release through it (tehas-app/tehas-industry#2834).
- On a host where an earlier 2.1 candidate ran the plugins part for a factory
  with no upstream, run `sudo ./bootstrap.sh plugins <user>` from this release
  once. It takes the old files out, and the factory reads GitHub directly
  again.
- On a host with the `plugins` switch on, a pinned plugin whose manifest names
  a start hook holds every start, since nothing in this release can answer for
  it. Leave such a plugin unpinned, name it in `TEHAS_PLUGINS_OFF`, or clear
  each start with `tehas phase lift <issue>` (tehas-app/tehas-factory#3298).

## v2.1.0-rc.1 (2026-12-15)

### Changes

- The changes list reads real issue comments and keeps every follower: a
  comment stands on a change when its own address names the pull request, the
  shape the host really answers, so the comments half is no longer empty; the
  next cursor is bound by the instant the first read began, so a change written
  between the two reads is not passed; and a reader with no cursor, or one far
  behind, pages to its caps and gets a full page with the cursor that resumes,
  where it met a too large answer for ever. A capped read of comments takes its
  ceiling from every comment it read (tehas-app/tehas-factory#5006).
- The start gate asks the door inside a bound: connecting times out, the ask's
  write and every read share one deadline, and the poll stops once its budget
  is spent, so a door that is not listening, never reads or dribbles answers
  cannot hold a start past its bound. Pins the step cannot read, or an instance
  max past its bound, hold every start; a plugin on the off list, or one with
  no record that says it serves, gates nothing. The issue number goes to the
  door as text (tehas-app/tehas-factory#5007).
- The four socket laws open their ports through one shared check
  (tehas-app/tehas-factory#5005).

### Known faults

- The start gate still cannot run a plugin's start hook: a plugin's hook is a
  script and the door runs only a component, so on a host with the `plugins`
  switch on, a pinned plugin whose manifest names the start hook still holds
  every start. The adopter action of v2.1.0-beta.8 stands. The fix follows in
  a later release candidate (tehas-app/tehas-factory#5020).
- A pinned plugin whose manifest the gate cannot read gates nothing, and says
  nothing, where v2.1.0-beta.8 held the start. The next release candidate holds
  such a start and writes a line for every plugin the gate passes over
  (tehas-app/tehas-factory#5020).
- The changes list refuses the older node ids the host still gives for pull
  requests and comments made before about 2021, so it cannot be followed on a
  repository that holds them (tehas-app/tehas-factory#5019). On a very large
  repository a follower can also stall or pass items over
  (tehas-app/tehas-factory#5016). No part of the product reads the changes
  list yet.

### Adopter action

- On a host with the `plugins` switch on, leave plugins whose manifest names
  the start hook unpinned on hosts that start work, or clear each start with
  `tehas phase lift <issue>`, until the start gate can run the hook
  (tehas-app/tehas-factory#5020).

## v2.1.0-beta.8 (2026-12-14)

### Changes

- A plan start and a development start on an instance that keeps the
  adapter host run again: core mints the session's token itself, in the
  starting process, and the start's fetch of the issue's linked images
  carries it, so the images of a private repository come with the session
  (#4986).
- The holder is wired: the host program asks the door now. When the
  `plugins` switch is on and a pinned plugin's manifest names the start
  hook, the dispatcher asks the door once for the issue before it starts
  a cycle. No answer is never `allow`: a refusal drops the start as the
  plugin's own answer refused it, and every other ending holds the start.
  A held issue is booked once, in the order first held, in the kept gate
  book; the status page and the health step read that book, so the held
  book names the issue, says the plugin and the reason, and gives the
  clearing words; and when systemd gives up restarting the operator, the
  crash loop alert names each held issue once and in that order. A
  person's lift, `tehas phase lift <issue>`, always works, with the
  operator down or not: it touches only the kept book, the door's socket
  is never opened by it, the start goes by with the door never asked, and
  the lift is spent once it has carried its start, after which a later
  no-answer can hold the issue again. Nothing turns the gate on by
  itself: pins are opt-in, and a plugin whose manifest names no start
  hook is never the gate's (tehas-app/tehas-factory#3300).
- The located rule now admits the account read by id with a variable only
  when the table declares that variable a number or a big id: a variable of
  any other declared type, and a path variable the table never declared, are
  refused at load, while the literal of decimal digits keeps its place. The
  read of the account of a login is as before. A law holds the two admitted
  types and the refusals around them. (tehas-app/tehas-factory#4889)
- The changes list now answers from a time cursor, oldest first, so a follower reads forward and never rereads the past (tehas-app/tehas-factory#4897). In this beta its comments come back empty and a change made during a read can be missed; both are fixed for the first release candidate (tehas-app/tehas-factory#5006).

### Adopter action

- On a host with the `plugins` switch on, a pinned plugin whose manifest names the start hook holds every start in this beta, because the start gate cannot yet run the plugin's answer: leave such plugins unpinned on hosts that start work, or clear each start with `tehas phase lift <issue>`, until the fix lands (tehas-app/tehas-factory#5007).

## v2.1.0-beta.7 (2026-12-14)

### Changes

- Security: a plugin that cannot answer never lets work past its gate.
  The operator gains a door: it listens on the socket given on its
  standard input, checks with the kernel who connects before it reads
  the ask, takes the run's place from its own cap, and runs the
  component with the four ports it links, `fs`, `log`, `git` and
  `model`; the other two of the six the world imports, `wasm` and
  `run`, are stand ins that refuse by name. Only the instance's login user,
  holding the instance's group, gets a run. The answer comes back keyed
  to its ask, so a reply left by an earlier ask never reads as this
  ask's answer. A gate asks the door one way and reads the ending the
  same way everywhere: every ending other than an answer that came back
  and says `allow` holds the act, whatever the grant's policy, and the
  held line says the reason. A core or an operator that dies before an
  answer, or halfway through one, leaves no answer on the channel: the
  call is cut and reads unavailable, and nothing of what came is read as
  an answer (tehas-app/tehas-factory#3300). The operator's unit
  starts the door mode now, with a start limit: a crash of the door is
  restarted by systemd, and a crash loop stays stopped. Until a host
  gives the door its socket on standard input the door stops on that
  setting and the unit stays down. The door is still off by default: no
  host program asks it yet. When systemd gives up restarting the
  operator, `tehasbot health` raises the crash loop as a host message of
  level alert and says core runs on; the message goes when the unit is
  out of the loop. The alert names each issue the gates hold for want of
  an answer, once each and in the order first held, when the holder
  wiring fills the tracker: the tracker is kept where the hold is
  decided, and no host program asks the door yet, so until that wiring
  lands the alert says core runs on and names no issue.
- On a host where the adapter host is installed and on, `tehas init-product`
  opens the product's first pull request through the code host port instead
  of running `gh pr create`. The base branch, the head, the title and the
  body it carries are the same, and the words the command says and the exits
  it takes are unchanged. On every other host it runs the gh line as before
  (tehas-app/tehas-factory#4373).
- The update's list of settings that are still being built now reads every
  line of instance.env the way the settings load reads it: the load runs the
  file as shell, and the list now decides each line from the values that
  shell left. A line whose value is empty once its comment and its quotes
  are off, like `TEHAS_ADAPTER_EGRESS_DENY= # none`, loads quietly and is no
  longer listed as a setting that is set (tehas-app/tehas-factory#4666).
- Every cargo-fuzz target of the fuzz workspace runs every night on a
  GitHub-hosted runner: each seeds itself from its corpus folder and
  fuzzes for 1800 seconds, and a crash is kept as an artifact for a week
  until a pull request moves the repro file into its corpus folder, where
  the gate runs it forever. A new target joins the nightly with its
  `[[bin]]` entry alone (tehas-app/tehas-factory#3352).
- Every pull request now checks the fuzz workspace's lock against the
  manifests it was built from, so a lock left stale by a merge fails the
  gate instead of a campaign (tehas-app/tehas-factory#3352).
- The attachment checker asks its operator for its issue. Where the
  instance has an adapter host settled, the checker's read of an issue it
  was not given is one ask of the tickets port, and the command line tool
  starts no process; when that operator cannot be reached, or its drop in
  names no socket directory, the read refuses with the operator's own words
  and asks GitHub no other way. Where no adapter host stands for the
  instance, the read runs the host's tool exactly as before, and every
  answer on that road is unchanged.
- The host now takes the release's default entry of the adapter's
  plugin through the signed vetted list's own acceptance path, not
  through the release signature alone (tehas-app/tehas-factory#4792).
  The entry rides a candidate list that carries its serial and, when
  the release's file names one, its expiry; the verifier port must
  answer for it as for any other candidate, an unsigned list is
  refused with the port's own word, and the serial floor holds the
  candidate only at or over the highest accepted serial. On a revoked
  entry the host falls back to the newest entry that is not revoked,
  and with none left the adapter is held with the cause named. An
  expired taken list turns off the auto-approval of new commits alone:
  the last approved adapter keeps running on its entry. Part of
  tehas-app/tehas-factory#4792.
- `tehas update` now fetches the package of each default entry of the
  release before it moves any code. The package is read over https from
  the entry's own repository, at the tag of the entry's own version,
  under the name the published packages use, and with no credential:
  the anonymous read is the only one asked, and a repository that
  refuses it ends the run instead of being asked again with a token.
  The staged package is unpacked under firm bounds: plain files only,
  no links or hard links, no absolute or parent paths, nothing outside
  the dist area but the package's own two root marks, and within size
  limits. The files under `dist/` are
  hashed by the same listing rule that draws the entry's dist hash,
  and must be the files the entry's own dist hash names. A package
  that holds no dist file at all is refused too, as is any file that
  stands outside the dist area. The check runs while the update still
  holds its lock and has stopped and started nothing of the host, so a
  package that
  is not the one its entry names, or one that cannot be fetched,
  refuses the run with a reason that names the package and the
  disagreement, and no unit is restarted. With the plugins feature off
  the update asks the entries' repositories nothing
  (tehas-app/tehas-factory#4792).
- The narrow view a plugin reads is readable by its owner and the
  operator's group and by no one else, and every mode of it is set after
  the whole view is written.
- Core refuses a view root that is not a setgid directory closed to
  others: bootstrap makes it. A view made before this change is made
  again.
- The contract's adapter-upstream lead and the upstream comment of the
  example settings file now say what the adapter host sends, now that
  the unit hands the four upstream settings over to it: with an
  upstream named the host sends, through that upstream and over the
  pinned mutual TLS, the requests its adapters make and the token mint
  the factory asks for; with `direct` it sends nothing to an upstream
  (tehas-app/tehas-factory#4851).
- The update's package check admits the two plain files every real
  plugin package carries at its root, the list of digests and the
  plugin's manifest: each stands admitted by its exact name, is held
  to the read bound of its kind, and is read out and hashed never.
  A plugin host updates to the package its entry names instead of
  refusing every published package it was ever given. A link or a
  place standing under either name, and every other member outside
  the dist place, still refuse the whole package
  (tehas-app/tehas-factory#4959).
- With an upstream named, every part of the factory now agrees on the bot it
  acts as. The preview chooser, a preview run and its verdicts, the push
  fault a cycle records and the dispatcher's push probe all answer the bot
  login the settings give, the line a person writes in instance.env, and
  none of them reads the older login kept in
  state/github/login of its own accord. Without an upstream that file
  answers as before.
- A first `tehas setup` with an upstream named can now clone the product
  repository on a host that was set up by bootstrap.sh: the run carries the
  adapter host's socket directory, read from the file bootstrap.sh wrote,
  into the commands that ask the factory's gh for a token, so the clone's
  mint reaches the host instead of dying on the clone. A run with an
  assignee set likewise asks the factory once the gh shim stands, so a
  valid TEHAS_ASSIGNEE no longer stops a fresh upstream setup.
- The release gate now fetches the adapter component that the release pin
  names and holds it to the adapter's world, the same comparison the pack
  itself makes, on every gated commit, proofs or no proofs. A cut that
  pins a component which is not of the world now fails the gate itself,
  instead of failing later, after the whole gate has passed, in the pack.


### Adopter action

None.

## v2.1.0-beta.6 (2026-12-14)

### Changes

- The release's default entry for the GitHub adapter and the adapter's
  component pin now name the published candidate v1.0.0-rc.9 of
  tehas-app/tehas-plugin-github in place of v1.0.0-rc.7: the pin's tag,
  its commit, the published asset digest and the entry's package digest
  and made-at time come from that release, and a law holds the two files
  to that one release so neither moves without the other. The entry is
  the release's default; the signed vetted entry of the final is a
  release step at the finals. (tehas-app/tehas-factory#3326)
- On a host with the adapter host installed and on, the image notices of a
  planning session and a refine session's filing of the drafted plan now
  ask the adapter host's operator, so they work where an upstream is named
  (tehas-app/tehas-factory#4762).
- `tehas plan` now refuses as `tehas start` does where the adapter host's
  socket directory cannot be settled (a drop in that names none), running
  no gh (tehas-app/tehas-factory#4762).
- The release's default entry for the GitHub adapter and the adapter's
  component pin now name the published candidate v1.0.0-rc.7 of
  tehas-app/tehas-plugin-github in place of v1.0.0-rc.6: the pin's tag,
  its commit, the published asset digest and the entry's package digest
  and made-at time come from that release, and a law holds the two files
  to that one release so neither moves without the other. The entry is
  the release's default; the signed vetted entry of the final is a
  release step at the finals. (tehas-app/tehas-factory#4792)
- Where the operator's site is served, a finish run no longer needs the
  command line tool on its path: the finish builds its host and asks its
  ports with the tool not on the path, and a call that names the tool
  there is refused by the host itself. The push keeps the host's git
  credential as before. Where the site is not served, a run without the
  tool is still refused before it begins, as it is today (#4882).
- Where an instance keeps the adapter host, a development start and a
  plan start now take the session's GitHub token from that host as an
  answer instead of minting one from the app's credentials: the answer
  goes to the container under the same name as before, and a host that
  refuses the grant, answers with no token or no expiry ahead, or
  cannot be reached stops the session with a named line and puts no
  token anywhere. Where no adapter host stands, the start works exactly
  as before. The adapter host does not answer this ask yet, so on a
  host that keeps it the session stops named until it does. Part of
  #4373.
- The update no longer lets a second list in under an accepted serial.
  A candidate that carries the stored list's own serial in different
  bytes is the double signing of one serial over two lists, which the
  reader already refuses beside its own state: the update's step now
  refuses it too, discards it, says it with both serials named, and the
  stored pair stays in force. A candidate that brings the accepted list
  again, byte for byte, still verifies and stands, as before.
- Three fuzz targets cover the adapter's request path: the URL and path
  builder, the request and answer header filters, and the origin and host
  name rules of the grants. Their fixed corpora run as ordinary tests of
  the gate, so a parser on that path that starts accepting what the spec
  refuses fails the gate without a campaign (#3352).
- Two more fuzz targets cover the adapter's GraphQL side: the persisted
  operation reader and the adapter's own body reader, and the search rule
  that holds every search to the instance's repository. Their fixed
  corpora run as ordinary tests of the gate, as the three before them do
  (#3352).
- The frame codec of the adapter's local socket gains its fuzz target: the
  decoder, a stream of frames through the connection's numbering and call
  rules, and a frame's body through the typed reader. Its fixed corpus runs
  as an ordinary test of the gate, among them the decoder's refusals of a
  float, a tag, an indefinite length and an integer past `i64` (#3352).
- When the plugin gate decides which entry runs, it now builds every
  case through the one blessed seam and never by hand, and the
  immutable id behind the blessed mark is read from the code host's own
  answer for the repository the plugin's entries name, never from the
  plugin, the manifest or the vetted list's text; where the host cannot
  ask, the gate passes none and the seam answers not blessed. A law at
  the gate proves a hand built case cannot reach the decision. No host
  program calls that decision yet: the switch's caller arrives with the
  rest of the plugin line (tehas-app/tehas-factory#4497, part of
  tehas-app/tehas-factory#4479).
- Every remaining plugin schema name is frozen for 2.1: the names and
  fields of the seventeen plugin schemas stay as the release ships them,
  and a later release adds to them and renames none
  (tehas-app/tehas-factory#4528).
- The host's located read rule admits the two account reads the plugin
  asks wait on: the account of a number by its account id, and the
  account of a name by its login. Each is a read alone, a single account
  segment under the user paths, credential gated as the repository reads
  are. Writes to those paths, anything deeper than the account segment,
  and every other shape stay refused as before. With the rule in place
  the plugin can answer what a person stands as to a project, who may be
  assigned, and what an account is, each after resolving a login or an
  id as the factory itself resolves them; the plugin's own mirror of the
  rule travels with its rounds.
- The host can now answer a read of a project's changes from a cursor:
  the page that lists the changes after the point in time the cursor
  names, oldest first, is admitted beside the pages by position, under
  the same credential and page rules. Its words hold the instance's
  repository alone, as the factory's own search rule reads a
  repository's name, and the two words of its order, `sort` and
  `order`, are held to their words: the time it was made or last
  changed, and up or down. A search that names no repository, or
  another, is refused, so the read never leaves the instance. Part of
  tehas-app/tehas-factory#4897.
- The list of work answers may name a blocker, a part or a mention of a
  ticket (tehas-app/tehas-factory#4898). Each names the tickets whose
  relation to it is the named shape: the tickets that wait on it, the
  tickets that are parts of it, and the tickets whose text mentions it.
  A field narrows as every other field of the filter narrows, and a
  copy that names none of the three reads a stored filter and lists
  exactly as it did before.
- The GitHub port asks no word of its own for the three shapes, so a
  filter that names one is answered refused of unsupported before any
  request, beside the kind and target refusals the reads already
  carried. The adapter plugin answers the shapes on the routes its own
  table names, under the credential and page rules the lists already
  carry.
- The adapter host now names the served repository to the plugin once,
  at load, before the instance hears its first call. The words come from
  the instance's own setting, and only the release's own rules for a
  repository are accepted; a setting that gives none names none. With
  the naming in place the plugin can write the repository into the words
  it answers with: the cite of an item, its page, the page that files a
  ticket, the files a text links to, and the meter, instead of answering
  them unwired. A plugin built before the naming carries no such export:
  it still loads and serves exactly as it did, and the host names it
  nothing for that.
- The build of the adapter host's typed bindings no longer depends on a
  copy of the world left standing by an earlier build. The recipe that
  makes that copy named only the world's own files as reasons to run
  again, so a checkout that arrived without the copy on a runner with a
  warm build cache never got one, and the bindings failed over the
  missing directory. The recipe now answers for the copy it makes: the
  copy missing from the tree calls the recipe back, so a fresh checkout
  builds on a warm cache as it always did on a cold one.
  Fixes tehas-app/tehas-factory#4940.
- A plugin view written in Solid JSX now checks when it binds a handler
  as a value or draws a link or a form. The kit's Solid exports the two
  helpers its compiler writes for them, `addEvent` and `claimElement`,
  so `tehas plugin check` no longer refuses `onClick={props.press}`,
  `<a href>` and `<form action>` for importing a name the kit lacks
  (#4756).

### Adopter action

None.

## v2.0.1 (2026-12-03)

### Changes

- The `factory_events` answer no longer shows the body of a private key: the block is carried from line to line, so the lines between a key's header and its footer are not answered, and neither are those of a read that starts inside one (#4110).
- The key mask now knows an armored PGP private key: a `-----BEGIN PGP PRIVATE KEY BLOCK-----` block is hidden whole like any other private key block, the old armor that says `SECRET KEY BLOCK` as well, and a public block stays in plain text (#4111).

### Adopter action

- Both fixes close ways a private key could be read, from the logs at write time and from `factory_events` at answer time. Rotate any private key your logs printed since you last checked them, and keep key material out of anything whose output reaches a log.

## v2.0.0 (2026-12-02)

tehas 2.0 makes pause the host flag alone, makes approvals carry proof, and stops a step whose read fails.

What 2.0 changes from 1.4.x:

- Pause is the host flag alone: `tehas pause` and `tehas resume`. The control issue is retired and is an ordinary issue now.
- The first update carries a live pause on the old control issue to the host flag, once. If it cannot read that issue, it pauses the host and stops with 69.
- Approval by comment is off by default (`TEHAS_COMMENT_APPROVAL`).
- Approvals carry proof. One given before 2.0 starts nothing.
- A read that fails stops the step that needed it and says which read failed.
- `tehas config set` changes the cycle counts of a running factory.
- 1.4.x gets security fixes for 30 days after the 2.0.0 releases of tehas, tehas-industry and tehas-obeya (`SECURITY.md`).

### Known issues

- A live poll can post the comment-approval reply again on a later poll (#4022, the live half).
- `tehas resume` does not take the pause lock, so an update running at that moment can put its hold back; the host stays held: resume again (#4142).
- Run `tehas pause` as the factory's service user. A pause run as another user, such as root, leaves a lock file the service user cannot open, and its later pauses fail with a permission error; remove state/pause.json.lock to recover (#4142).
- A multi-line private key can show in the MCP log read, search and events, which mask line by line, and the mask does not know a PGP private key block (#4019, #4031, #4093, #4110, #4111).
- `tehas state unpack` can lose this host's token when moving a later token fails (#4102).
- A factory near 5000 open pull requests makes up to 50 page calls a poll, and the read has no time limit (#4072).
- A run's analytics events can be lost for good when storing them fails after the status file is written (#4082).
- `tehas stop` on a read-only instance succeeds while writing nothing (#3653).
- Read-only mode is not yet seen on a host.
- Past 200 issues the queue shows the 200 most recently changed, and a cut read can lose a closed event (#3912).
- An idle poll reads the repository's labels twice (#3821).

### Changes

- `tehas answer <issue> <choice> --by <login> [--json]` answers the question a stopped ticket or a planning session waits on, for a person, from a program on the host such as an industry: `retry`, `retry-text` or `park` for a stop, `option:<k>`, `update`, `end` or `--text <file>` for a planning question. `--by` must be an account of `TEHAS_ALLOWED_LABELERS`, or it stops with 78. The answer is recorded in the state store with who gave it and when, and the next poll acts on it as on a reply of that account that names the same choice (#2782).
- `tehas answer <issue> --text - --by <login>` reads the reply in words from standard input, for a program that may not write a file on the host. It is bound to 1 MiB, as a file is, and empty input stops with 64 (#2782).
- `tehas api --json` lists the feature word `answer` in `features`: a program that manages factories of more than one release checks for it before it uses `tehas answer` (#2782).
- `tehas question <issue> [--json]` prints the question an issue waits on and its choices, each in the words `tehas answer` takes, so a program can show them and answer one. `tehas api --json` lists the feature word `question`. The store is at schema 25: a stop's question keeps the choices it was asked with (#2782).
- A retry an answer asked for is recorded with `how` `answer` in `tehas history`, the start comment and the approval record (#2782).
- The state store is at schema 24: it adds `answers`, the answers `tehas answer` gave, each bound to its question, and a cycle's `how` may say `answer` (#2782).

- The tick boxes are gone. A stopped cycle's comment and a planning question list their choices as plain lines, each with what it leads to and ending in a full stop, and ask a reply: a stop's by the word of a choice it offers (`retry`, `retry-text`, `park`), a planning question's by the number of one of the planner's options, by `end`, or in your own words. A bare number answers a planning question with no options of its own in words. A stop that offers no retry, a second develop timeout on the same text, asks nothing: its comment says to split the issue or edit the body. Nothing reads a tick any more: a box ticked in a comment of before 2.0 does nothing at all. Answer a stop by a reply from an allowed account or through `tehas answer`. A stop's reply stands until it is acted on, declined by the factory's note, or replaced by a newer reply that chooses. A newer reply that names a choice the stop does not offer starts nothing, and the older choice does not act either: the factory answers once that it is not offered. A retry a reply answered is recorded with `how` `reply`, one `tehas answer` gave with `how` `answer`. The park's hold now says "edit the body, or reply to the park comment with the word of one of its retries" in `tehas status`, `tehas blockers` and `held.clear`, and a park that offered no retry is held with "edit the body, or split the issue with `tehas:plan`" (#2782).
- The state store is at schema 26: a cycle's `how` may say `reply` (#2782).
- `tehas labels` makes the labels from the table compiled into the console and no longer reads `~/tehas/lib/labels.tsv`, so a missing or malformed installed table no longer stops it with 78. It prints one line, `made the tehas labels`, in place of one line per label. A label it cannot make is named with the reason, and the command exits 1. Its words are not contract; its exit status is (#2962).
- `tehas resume`, the label checks of `tehas plan` and `tehas dev`, and the images of a cycle started by hand match a login of `TEHAS_ALLOWED_LABELERS` ignoring ASCII case, as GitHub logins are one account in any case; the login they print is in lower case. 1.4.x matched exact case (#2962).
- The user id check ignores ASCII case too: a login that differs from a listed one only in case must carry the id recorded in `state/account-ids`, or it does not count. `tehas update` and `install.sh` record ignoring case: a pair recorded for the login in another case is its pair, so an id that changed stops them as before, and `--accept-id` takes the login in any case (#2962).
- `tehasbot status` reads the shipped issues of the dashboard's `completed` list, and the ones to give `tehas:shipped`, through the tickets port, each poll reading the issues closed since an hour before its last read that answered (a day back the first time), and keeping up to a hundred, newest closed first. After an update the list starts short and fills over a few polls. An issue closed only by a merged pull request of another repository is no longer shipped, and one closed by another repository's unmerged pull request while a merged one of this repository closes it now is. An issue that is reopened stays in the list until newer ones push it out. A read that fails, or names more than a hundred issues closed since it started, keeps the list as it was and says so in `stale` and a `WARN status:` line, and the next poll asks from the same time (#2992).
- The README calls tehas 2.0 an alpha, not for production, in place of experimental. The features page still says how far each part has been seen working.
- One function decides how a work run ended, and four ends in the analytics change. A run `tehas stop` stopped is `stopped` and a lost run is `failed`; both were `parked`. A run that parked is never `merged`, `stopped` or offered: a parked run that claimed a merge the report did not find, and a parked run whose issue closed or that was interrupted, end as `handoff`, `failed` or `parked`. Runs recorded before the update keep their outcome.
- The outcome `pr` is `offered`: a run that left a change for review and did not park. The analytics' `runs.outcome`, the report's `runs` counts, and the MCP tools `factory_sessions`, `factory_stats`, `factory_outcomes` and `factory_park` use the one word; `pr` is no longer taken. `prShare` is `changeShare`, `v_versions.pr_share` is `change_share` and `oneAttempt.pr` is `oneAttempt.change`: each counts the runs that reached a change, offered or merged.
- `tehas-ports` has the events of 2.0: their names, payloads, envelope and a small in-process dispatcher, for a program that vendors the crate. Nothing raises them yet; the raise points come in later steps of 2.0.
- Every start of a cycle has its line in the history. A start the cycle refused writes a line with the outcome `refused` and the exit status its unit left; `tehas stop` writes one with `stopped`; a cycle that died without a word writes one with `lost`, ended when it was last heard from. Before, these three wrote only the short list of ends the dashboard shows. `tehas history` and `tehas export` list a work line that has no exit status.
- A lost cycle is ended by the next start of its issue, as before, and now also by the poll: an open record whose lock no process holds is ended through the state store's new `cycle-end --lost`, which the store takes only while the lock is free and the cycle has not been heard from for two minutes, as the dashboard shows it lost.
- A work line written after its end, a lost cycle's, has `recorded`, when it was written; `--after` lists it once, in the order the lines were written. A line of a cycle a signal stopped has `signalled: true`.
- The history keeps an issue's 50 newest lines by the order they were written, not by their end, so a line written late is never the one dropped first.

- The state store moves to 2.0's schema, 35 (`tehas update` migrates it); in its step to schema 31 a line of the history says whether a cycle's report wrote it (`cycle_history.reported`). The record of an approval reads only those lines, so a refused, stopped or lost start does not move the base a refresh rests on, the count of refreshes or the easy merge, as before.
- `tehas stop` says the record of a cycle was already ended, and how, when the poll ended it as lost just before the stop did, in place of saying it ended it as stopped.
- `tehas api --json` prints `store`, the id of the factory's state store, and the feature word `cycle-ids`. `tehas state pack`, `unpack` and `load` keep the store's id and its attempts, so a moved factory never gives a cycle id twice.
- `tehas status --json` prints `cycle`, the cycle id `<issue>-<attempt>` such as `12-3`, with `how` and `by`, on each running cycle; the health file's cycles carry `attempt`, `how` and `by`. `since` is the second the cycle's history line prints as `started`.
- `tehas history --json` and `tehas export` print `cycle`, `end` (one of `offered`, `merged`, `handoff`, `parked`, `failed`, `refused`, `stopped`) and `change` (the number of the pull request, beside its address in `pr`) on every work line, and every work line has `started`: a line the store holds no start for started when it ended.
- The All hands label is gone. `tehas:all-hands` on the control issue is no longer read: `tehas status` prints no `all-hands` line, `tehas status --json`, `live/status.json` and `checks` of the health file have no `allHands`, and the dashboard shows no "all hands" mark. `tehas labels` no longer creates the label, and `tehas api --json` no longer lists the feature word `all-hands`.
- The millwright's grant is gone. The bot's `tehas:ready` no longer starts a cycle again on an issue a person approved before, and the feed no longer starts an issue a person wrote: the poll takes the label off as it does an outsider's. A program starts work for a person only through `tehas start`. The millwright's markers stay: it still answers planning questions in a session a person started, asks for a finish on a person's approval of the text as it is, and starts an epic's sub-issues under `TEHAS_MILLWRIGHT_EPICS=on`.
- `TEHAS_MILLWRIGHT_MAX_RETRIES`, `TEHAS_MILLWRIGHT_FEED` and `TEHAS_MILLWRIGHT_MAX_FEEDS` are no longer read. A line of one still loads; the load says so once and drops it.
- `tehas api --json` no longer lists the feature word `millwright-grant`.
- The millwright's comments marked `action=retry` or `action=change` now do nothing: they only went into the record of a grant's start. Its `action=answer` and `action=finish` comments work as before.
- The state store's `approval-current` no longer answers `millwright_starts` or `fixer_starts`, `approval-view` no longer gives `fixer_starts` or `park_lifted`, and `approval-record` refuses an input that holds `park_lifted`.
- The millwright's old name, the fixer, is gone from what tehas reads and writes. The state store's schema 28 drops `fixer` from what a cycle's `how` may say and `fixer-refused` from the planning notes, and writes `millwright` and `millwright-refused` in any row that still said them. `store approval-record --how fixer`, `store history-show --how fixer` and `store plan-note --kind fixer-refused` are refused; use `millwright` and `millwright-refused`.
- The approval record a cycle is given says `how: "millwright"` for a millwright's start, and a cycle no longer takes one that says `fixer`.
- `store plan-view` marks a millwright's answer `millwright` and lists the refused replies under `millwright_refused`, in place of `fixer` and `fixer_refused`.
- Analytics rewrites a run recorded as `fixer` to `millwright` in `runs.how` of `state/analytics.db` when it opens the file, and marks a planning turn the millwright's only when its answer says `millwright`.
- The dispatcher's log and its comments on an issue name the millwright, not the fixer.
- The `tehas:prototype` label and the `prototype` kind are gone. `tehas labels` no longer makes or pins the label, and nothing reads it. A ticket not yet in line is still an Idea: an open issue with none of the queue's state labels.
- `TEHAS_ISSUE_TYPES` maps only `improvement`. A `prototype=` pair still loads, with one warning line, and is dropped.
- Neither `tehas update` nor `tehas setup` deletes the label from a repository. Where it is still there it does nothing, and a leftover `tehas:prototype` line in `state/labels` is not read.
- The spec mark is dropped. It was still being built and a release refused it. A `Spec: <link> sha256:<hex>` line in an issue is now plain text: the poll does not read it, a start fetches and pins no spec, a cycle is given no `spec` or `approved.json`, and no pull request is checked for a `<!-- tehas:spec v1 -->` block or parked as `spec-block`. `"spec-pipe"` is gone from the `flags` of `tehas api --json`. Lean's `pi-spec v1` block is a different thing and stays.
- `TEHAS_SPEC_PIPE` is no longer read. A line of it still loads, with one warning line that names it, and the setting is dropped.
- The state store moves to schema 32 (`tehas update` migrates it): the new table `links` holds the links of a ticket to its blueprints, one row a blueprint with who made it, in which realm, when and how (`opened` or `linked`), written only by the store's new `link-record`. On every setup 2.0 runs, ticket and blueprint are one item and the table stays empty. `tehas state check --json` counts it in `rows`.
- `state/account-ids` names each pair's realm: one `<realm> <login> <id>` a line, the realm `code-host` or `tickets`. A 1.x line, `<login> <id>`, is read as the code host's, and `tehas update` writes the file once in the new form; every later write is in it. A line of any other shape stops `tehas update` with 78 naming the line, and no listed login counts until it is fixed.
- The contract describes 2.x. `host/docs/contract.md` names what is public through every 2.x release, and lists every change 2.0 makes, each with its pull request, its readers and what an adopter does, under "Changed in 2.0".
- The contract names `tehas start`, called by a program for a person signed in to it, as the one way a program starts work for a person, now that the millwright's grant is gone (#2894).
- The update to 2.0 is supported from 1.4.x only, and a host upgrades its factories and the programs that run them together.
- `tehasbot refresh --pr N` is no longer public: `tehasbot` is internal, every verb of it. `tehas refresh --pr N` is the command.
- `api/surface-2.0.txt` lists the public surface of 2.x in place of `api/surface-1.0.txt`. From 2.0.0 its lines are only added.
- 2.0 rewrites no setting. Each line of an instance is kept, dropped with one warning because its feature left core, or refused with 78; the contract lists which.
- The analytics database, `state/analytics.db`, moves to 2.0's schema, 8, the first time it is opened after the update. The migration drops `samples.watts`, which nothing writes since energy use left core, and `runs.contractor_id`, which no release wrote a value in: outsource was dropped. It keeps every other column and every row. A file of schema 4, from 0.30.x or 1.x, is migrated in place. `tehas analytics copy --json` reports schema 8.
- A cycle's `gh issue edit` through the relay is made only if the issue's title and body did not change while the host read it. When another account changed them, the cycle's `gh` fails with one line asking it to read the issue again (#2958).
- `tehas start`, `tehasbot preview`'s notice and `tehas init-product` say a failed GitHub call in tehas's words, one fixed line per kind of failure (`not found, or not visible to this actor`, `this actor may not do this`, `the budget is spent until later`, ...), after their own context. They no longer pass on gh's words or `HTTP <status>`: the notice's `no such pull request (HTTP 404)` and `GitHub refused the call (HTTP 403)` are now `not found, or not visible to this actor` and `this actor may not do this` (or `the budget is spent until later` for a rate limit), and `tehas init-product` no longer prints gh's standard error when the pull request is not opened.
- `tehas setup`, `tehasbot github-token` and the release's `console pins` say a failed call to GitHub, or to a site a pin is read from, in tehas's words, one fixed line per kind of failure (`not found, or not visible to this actor`, `the credential is no longer good`, `the site could not be reached`, ...), after their own context. They no longer pass on curl's words or `HTTP <status>`.
- The approval record no longer carries `comment_links`: the state store refuses the key on a new approval, and an approval stored before 2.0 that holds it loads with the key ignored. `attach issue` no longer takes `--comments` or `--allowed`.
- `cargo xtask config-check` takes `--env <file>`, a file in the form of `~/.config/tehas/env` that stands for the host's. A line `NAME=<redacted>`, unquoted, counts as set with its value unchecked, so a model key that `models.json` names no longer fails a directory that `tehas update` would load (#2949).
- Labels starting `tehas:p-` are reserved for plugin phases. The dispatcher, the tidy and `tehas labels` leave them as they are, and they authorise nothing. No plugin can remove approval by `tehas:ready` or the human merge (#2930).
- The ports' ticket digest gives the site's own label names, `labels`, every one in the site's order, beside the marks: for a page or a line people read, never a decision input. The GitHub adapter fills it from the read it makes for the marks, with no extra call; a digest stored before it reads with none (ports spec, Decided 130).
- The GitHub adapter refuses a text that holds the closing words of one of tehas's markers (`<!-- /tehas:...`) or a marker's words with no `<!--` around them, in five more writes: a blueprint's open, edit and comment, a comment on a pull request, and a commit status's description. Before, these writes refused only an opening marker. The write is refused before anything is sent, as the tickets' notes and edits and the opening of a pull request already did. A blueprint's body that holds such words is no longer overwritten by an edit of its text: the edit is refused, as it was for a body with an opening marker (#3226).
- The repository is `tehas-app/tehas-factory`. Only its name changes: the commands, paths and settings keep theirs. Releases, the installer's address and the `$id` of every schema in `api/` name it. The old name, `tehas-app/tehas`, still works while GitHub redirects it, and `tehas update` says so when `TEHAS_RELEASE_REPO` names it, or, on a host that updates from its checkout, when the checkout's `origin` does.
- `tehas question` with no issue lists the question each issue waits on, and `tehas question --after <id>` every question whose number is greater than `<id>`, the answered and the withdrawn among them, in number order (`--after 0` lists them all). With `--json` each is one object of `questions` with `id`, `issue`, `kind`, `comment`, `askedAt`, `cycle` on a stop's question, `answeredAt` on an answered one, `withdrawnAt` on a withdrawn one, and `choices`; the object is `api/questions.schema.json`, and a factory that has the list names `questions` in `features`. A planning question the issue no longer waits on has no `choices`: its options are kept only while it waits.
- `tehas question <issue> --json` prints `askedAt` where it printed `asked_at`. The old name is not kept.
- `tehas question --json` prints `comment`, the id of the comment on the issue that asked the question, on the question of an issue and on each question of a list. It is left out when the store has no comment for the question, and is never null.
- `tehas limit --json` prints `set`, the time the limit was written, kept in `state/limit.json`, and so does the `limit` of `tehas drain --json`. Setting the same limit again keeps it: the same limit is the same `cycles`, `plan` and `reason`, so a renewal that only moves the expiry keeps it too. Another limit takes the time it is written at, and after `tehas limit clear` there is none. `tehas limit set` takes `--json` and then prints that object in place of its words. No two limits share a `set`: another limit written in the same second takes the next. A limit set before the update loads as it is and prints no `set` until it changes.
- A cycle's `cycle.ended` is now raised also when its start is refused before its runner runs, when `tehas stop` ends the record, and when a cycle is ended as lost by the poll or by the next start. The process that wrote the cycle's line of history raises it, so a late report or stop raises no second end. The dispatcher raises `question.asked` for each question it records, a planning turn's among them. Each end and question is raised at most once: one whose write was retried after its answer was lost is not raised, and `tehas history` and `tehas question --after` stay the record a consumer reads for what it missed. `tehas stop` writes its event line to `logs/dispatch.log` (#2940).
- The plugins' hook after a cycle is named by its event: the grant and the ask are `hook:after:change.offered`, and a manifest's hook is at `after:change.offered`. `hook:after:work` and `after:work` are refused, saying the new word; no alias is kept. Plugins stay a feature still being built.
- A cycle raises its events: `cycle.started` once its start is on record, and after its report `cycle.parked`, `question.asked` for a park's question, `cycle.ended` and `change.offered`, in that order. Each carries what `tehas status`, `tehas history` and `tehas question` then print. The cycle's log has one line per event, `event` and its envelope as JSON. `tehas api --json` lists the feature word `events`. Nothing is sent to another program.
- The plugins' hook after a cycle is asked on `change.offered`. Its request and the hook's `/run/context.json` carry the event's envelope as `event`. Plugins stay a feature still being built.
- `tehas history` counts `repeat` over every line the store keeps, so a page read with `--after` gives a park the same count as the whole history does. Before, a page that began partway through a run of parks counted only what it listed.
- The events have their contract: `api/events.txt` names them, `api/event.schema.json` is the envelope, and each event has a schema with two samples in `api/`. The start gate's ask and a gate's answer have schemas too, for 2.1. No factory raises an event yet.
- The shared kit gains `events.js`: `raise(envelope)` dispatches a factory's event on a page as `tehas:<event>`, such as `tehas:cycle.ended`. A page that shows many factories may raise the events it builds from its own stream.
- The state store moves to 2.0's schema, 35 (`tehas update` migrates it); its step to schema 30 makes these changes. The how word `label` is `approved`: `cycles.how` takes `approved` and no longer `label`, and every `label` in the cycles' how, the cycle history's how and the approvals' how, label and started how is rewritten. `tehas history`, `tehas export`, the approval record, `libexec/store approval-record --how` and `history-show --how`, and the MCP server's `factory_sessions` take `approved` and no longer `label`. A planning turn's first how in analytics is `approved` too.
- A question has the store's own number (schema 30): `questions.id` is given in order and never reused, the existing questions numbered in the order they were asked, and the id of the comment that asked it is kept beside it, read only by the store and the code host's side of the poll. The answers move with their questions. `id` in `tehas question --json` and `question.id` in `tehas answer --json` are that number, no longer the comment's id.
- A withdrawn question is kept with when it was withdrawn (`questions.withdrawn_at`), not deleted, and its answer stays with it. It is no longer on record and takes no answer.
- The cycle history keeps when each line was written (`cycle_history.recorded_at`, the line's end on the lines there), and a line of the v0.30 ledgers with no start time takes its end as its start. `cycle_history.signalled` is laid for the events work, 0 on every line there.
- The state store has an id of its own, 32 hex digits from the host's random source, kept in `meta` under `store`: a new store gets one when it is laid, and `tehas update` gives one to a store that has none.
- The analytics database, `state/analytics.db`, moves to schema 7 the first time it is opened after the update. The end word `pr` is `offered`: `runs.outcome` takes `offered` and no longer `pr`, and every `pr` outcome and every `label` how is rewritten. `v_versions` counts `offered` with `merged` in its share of the runs that reached a change, whose column `pr_share` is `change_share`. The stats report's `runs` count and the MCP server's `factory_stats`, `factory_sessions` and `factory_outcomes` say `offered` in place of `pr`. A file of schema 4, 5 or 6 is migrated in place; `tehas analytics copy --json` reports schema 7.
- A question still open when a host moves to 2.0 is asked again in 2.0's words, the old comment's words that asked for a tick saying to reply instead. `tehas update` marks it (store schema 27, `questions.reask`), and the first poll posts it once more as plain lines answered by a reply, records the choices it offers so `tehas question` lists them, adds one line to the old comment that links the new one, and takes the old one off the record. A stop of before 2.0 that offered no retry is not asked again, since 2.0 asks nothing of it: its old comment says it is closed (#2782).
- `retry-tick` is gone. The state store's step to schema 27 rewrites every `retry-tick` in `state/tehas.db` to `reply` (the cycles' how, the approvals' how, label and started how, and the cycle history's how), analytics rewrites `runs.how` in `state/analytics.db` each time it opens the file, and `tehas history`, analytics, the MCP server's `factory_sessions` and the approval record no longer take it (#2782).
- The Protolab is removed. `tehasbot protolab` and its units `tehas-protolab.timer` and `tehas-protolab.service`, `live/protolab.json`, `tehas prototype file`, the `/tools-protolab` page and `"protolab-zip-url"` and `"prototype-file"` in the `flags` of `tehas api --json` are gone. Its plumbing stays under neutral names: the store of an item's files and its page, served by the edge router at `item-<n>.<domain>` from `~/tehas/items`. A `TEHAS_PROTOLAB_URL`, `TEHAS_PROTOLAB_ZIP_URL`, `TEHAS_PROTOLAB_ZIP_HOSTS` or `TEHAS_PROTOTYPE_FILE` line still loads: it is not read, and every command warns of it once.
- The business page leaves core. `/business` is no longer served, and `fun/business.html`, `business-view.js`, `business.css` and `mode.js` are gone. It returns in 2.1 as the plugin `business`.
- The front page `/` is the factory floor in both designs, as `/floor` is. `TEHAS_DESIGN=beesknees26`, the default, draws it in the beesknees26 theme; `TEHAS_DESIGN` keeps both of its values.
- The factory floor calls an open ticket that carries none of the queue's state labels Idea, as the business page did: the door, the board's filter and the summary say IDEA where they said NOT ON THE LINE.
- The 17 rules other pages take from `business.css` by selector are in `/fun/pages.css`, with the same text. No page of tehas links it.
- `cargo xtask config-check --settings <instance dir>`, run in a checkout of 2.0, runs on an instance's settings the checks `tehas update` runs before it installs, so a host can be checked before it is updated. It prints `dropped <NAME>: <reason>` for each setting 2.0 drops with a warning, `fail <NAME>: <why>` for each it refuses, then `pass` (exit 0) or `fail` (exit 78). 2.0 rewrites no setting.
- Energy use leaves core. `tehasbot energy`, `tehas-energy.service` and `live/energy.json` are gone, and with them the Energy use section and live meter of the factory floor, the business page's live strip, `energy` in `tehas top`, `live/top.json`, the ten-day report, `live/analytics.json` and the MCP tool `factory_stats`. It returns in 2.1 as a plugin fed by the host's `feed:mesh`.
- `TEHAS_ENERGY`, `TEHAS_ENERGY_URL` and `TEHAS_ENERGY_SOURCE_URL` are no longer read. A line of one in `instance.env` loads with one warning line; one in `~/.config/tehas/env` is ignored.
- `tehas update` and `install.sh` stop, disable and remove `tehas-energy.service`, and remove `~/tehas/live/energy.json`, where an earlier version left them.
- Images described by the model (`TEHAS_WORK_DESCRIBE`), the text files an issue links (`TEHAS_WORK_FILES`), unpacked zips (`TEHAS_WORK_ZIPS`) and the attachments of comments (`TEHAS_WORK_COMMENTS`) left core. A cycle and a planning session are given the issue's images alone, with `TEHAS_WORK_IMAGES=on`, and the comments of a retry as before. The four return in 2.1 as the `given` plugin, through a hook before a cycle starts. Describe and text files at a planning turn do not come back.
- An instance that still sets one of the four loads: the setting is ignored, with one warning line each.
- The approval record no longer lists `comment_links`. A millwright's note lifts a park's hold only where the instance gives a cycle images.
- `tehas dev --issue` needs `TEHAS_WORK_IMAGES=on` and gives the issue's images alone.
- The host panel leaves core. `tehasbot top`, `tehas-top.service` and `live/top.json` are gone, and with them the Host section, menu link and head chip of the factory floor and the host section of the plain dashboard. It returns in 2.1 as the plugin `hoststats`, fed by the host's `feed:host`. `tehas top` in a terminal stays as it was.
- `TEHAS_TOP` is no longer read. A line of it in `instance.env` loads with one warning line.
- `tehas update` and `install.sh` stop, disable and remove `tehas-top.service`, and remove `~/tehas/live/top.json`, where an earlier version left them.
- Outsource is dropped in 2.0, with the model proxy and the contractor program. It was still being built: no release could turn it on. Gone are `tehas outsource`, `tehasbot outsource-proxy`, the programs `tehas-proxy` and `tehas-contractor`, `tehas-outsource-proxy.service`, `outsource` in the `flags` of `tehas api --json`, `contractors` in `tehas status --json` with the sample `api/status.outsourced.json`, the MCP tool `factory_contractors`, `live/contractors.json`, and the vipune stand-in of the sandbox image.
- `TEHAS_OUTSOURCE` and `TEHAS_OUTSOURCE_TIMEOUT`, `_GRACE`, `_RETRIES`, `_REST`, `_REPOS`, `_CONTRACTORS`, `_JOIN_TTL`, `_PROXY_ADDR` and `_PROXY_IDLE` are no longer read. An instance that still sets one loads as before, with one warning line that names it, and the setting is dropped.
- The state store's migration at the update drops the five tables of outsource, `contractors`, `join_codes`, `jobs`, `job_history` and `issue_attempts`, which no release wrote a row of, and keeps every other row. `store init` and `store migrate` no longer take `--outsource`, and the store's contractor, invite and job verbs are gone.
- `tehas update` and `install.sh` stop, disable and remove `tehas-outsource-proxy.service`, and remove `libexec/tehas-proxy`, `libexec/tehas-contractor`, `live/contractors.json` and `sandbox/vipune-shim`, where an earlier version left them.
- Panels leave core. `tehas panel` and `live/panels.json` are gone, and the front pages no longer show the pages it set. `tehas api --json` no longer lists the feature `panels`. They return in 2.1 as the plugin `panels`.
- The dock stays: a host bridge menu item and a plugin's view still open in it. The front pages load it as `/fun/dock.js` and `/fun/dock.css`.
- A plugin granted only v1's `view` is now listed in the plugins menu, under its label, in place of a panel `p-<name>`.
- `tehas update` and `install.sh` remove `~/tehas/live/panels.json`, where an earlier version left it.
- The review loop leaves core: `tehasbot review`, `tehas-review.service` and `tehas-review.timer`, and the store's `review-issue` and `review-file` verbs are gone. It returns as a plugin in 2.1. `tehas api --json` no longer has `review` in `flags`.
- `TEHAS_REVIEW` and `TEHAS_REVIEW_REPO` are no longer read. An instance that still sets one loads as before, with one warning line that names it, and the setting is dropped.
- `tehas update` and `install.sh` stop and remove `tehas-review.timer` and `tehas-review.service` where an earlier release left them.
- The product wiki left core. It was still being built and a release refused it; it returns as a plugin in 2.1. `tehas wiki`, `tehasbot wiki`, the `/wiki` page and the dashboard's wiki link, `live/wiki.json`, the units `tehas-wiki.service`, `tehas-wiki.timer`, `tehas-wiki.path`, `tehas-wiki-status.service` and `tehas-wiki-status.timer`, the sandbox kind `wiki` and `"wiki"` in the `flags` of `tehas api --json` are gone. A `TEHAS_WIKI` line still loads: it is not read, and every command warns of it once.
- `tehas stop` on a pull request's number, or a number with no issue, says `#12 is not an issue; tehas stops only issues` and exits 1, where it said the labels could not be read. tehas reads such a number as no issue now: 1.x read a pull request's number as an issue's.
- `tehas update` with gh signed in lists tehas's releases and downloads one through the code host port. The list now reads every page of releases, not only the newest 100. The three files of a release are each fetched alone, through a scratch directory under the system's temporary directory, and a file over 1 GiB is refused before it is fetched. When the list or a download fails, the message says why in tehas's words ("could not list the releases of <repository>: timed out before sending"), not gh's. With gh signed out, the list and the download still come from the public address, as before.
- `tehas update` no longer asks `gh auth status` which way to read the releases. It asks with gh, and reads with no credential only when gh's answer says it cannot: gh has no credential, its credential is refused, it may not read the repository, or there is no gh to run. A failure of GitHub's, or one that may have reached it, fails the update with its reason and no longer turns to the public address.
- With no credential, the list and the download go through the code host, as the signed-in ones do. The list reads every page of releases, not only the newest 100. Each file is read by its id from GitHub's API, following at most two redirects to GitHub's own file hosts, over https alone. A file over 1 GiB is refused before it is fetched, and one served at another size than listed is refused. A failure says `could not list the releases of <repository>: <reason>` or `could not download <file> of <repository>: <reason>`. A private repository adds "(a private repository needs gh signed in)", as before.
- The anonymous reads keep GitHub's rate budget in `state/ledger.json` of the home.
- The plugins' gate and `tehas plugin call --login` ask GitHub through the GitHub adapter, and no longer read `TEHAS_GITHUB_API`: they always ask `https://api.github.com`, with every token and secret on curl's standard input.
- The dispatcher's branch check (`TEHAS_BRANCH_CHECK`) reads the check on the branch's head through the code host port, which folds every run and commit status of that name, so a passing job of one workflow does not hide a failure of another workflow's job with the same name. A failing commit status with the check's name now holds new cycles too, as a failed check run does. A poll that checks the branch makes four reads of GitHub for it where it made one: the branch's head commit, its check runs, the workflow runs they belong to and its statuses. When the code host refuses to say the check, the poll says once each poll `WARN: the code host refused to say the checks of <branch>; the factory's account may lack a permission (host/docs/github-app.md#the-permission-to-read-the-checks)`, and the check is unreadable, never passed. That section of the GitHub App page says how to give an app made before "Actions: Read-only".
- The dispatcher matches a login of `TEHAS_ALLOWED_LABELERS` ignoring ASCII case, as the console's checks do: a label applied by `Alice`, with the user id recorded for `alice`, now starts a cycle. 1.4.x matched exact case.
- The dispatcher's claim of an issue is three writes in place of one: the `tehas:running` mark, then the label it takes the place of off, then the `TEHAS_ASSIGNEE` assignee. That is one more GitHub request per claim. A poll stopped between them leaves the issue marked running, so it is never started twice. An assignee login that cannot be resolved is said once in `logs/dispatch.log`, and that poll's claims go without one.
- The finish replies point to the manual for the marker's form instead of quoting it: a refused ask and a poll's stopped finish name `/operating#finishing-a-stopped-cycle`, where the first line of the ask's comment is written.
- A read-only host's dispatcher and cycle no longer record a journal row or send a request for a write to GitHub. They log the write they did not make in `state/read-only.log` and go on as before.
- A comment whose text holds one of tehas's markers, with no marker given beside it, is not posted. The dispatcher says so in `logs/dispatch.log`. Nothing in tehas writes such a comment today.
- A cycle started by hand fetches an issue's images and links only while `tehas:ready` is on and an allowed account applied it. A label taken off since no longer counts for the account that applied it. 1.4.x counted the newest application, removed or not.
- **File as a new issue** in a refine session files the drafted plan again. It ran `plan --confirm` inside the planner's container, whose token reads issues alone, so GitHub refused it. The host now files the plan exactly as the question showed it, as the factory's account. A plan too long for its comment is not filed. A try that may have filed it is looked for before the next try files, so a plan is never filed twice.
- A planning or refine session's label changes are one GitHub request per label: those that go on first, then those that come off. A poll stopped between them leaves the issue more held, never unflagged. A part that fails, or that may have been posted, is said in `logs/dispatch.log`.
- The plan written onto its issue keeps the issue's markers. Before, writing the plan replaced them with the plan's text, so a restraint on the issue was lost. Now it survives the plan edit.
- The state store moves to schema 33 (`tehas update` migrates it): `questions.body_form` says what a question's sum sums. 2.0 sums a question's visible text alone, without tehas's markers (`visible`); every sum of before is marked `rendered`, the comment as it was posted with its markers in. The first poll that reads such a question's comment adopts it in place, summed by its visible text when the comment reads as it was posted and with no sum when it was ticked or edited since, with one `INFO` line: it writes nothing to GitHub, edits no comment, changes no label and asks nothing again. `question-known` names the form as `sum_form`, and the store's new `question-adopt` makes the change.
- A pull request's checks hold the newest run of each workflow, not only of each check name. A workflow triggered again on the same commit by another event no longer hides the older run's failure: the checks stay failed until the workflow that failed is itself re-run and passes. Two workflows with a job of the same name are both counted.
- A gh with no credential for GitHub (gh's exit 4, "authentication required") is now told as "the credential is no longer good", where it was "the site failed; it may have been sent". gh asks nothing in that case, so nothing is read again for it: the poll says a write it could not make once, in place of a warning that the next poll reads it, and a cycle's end fault names the factory's own credential, not GitHub.
- The `gh` calls tehas's programs run themselves send a rate-limited write once: the poll's, those of `tehasbot status` and the tidy, the console's commands, and the cycle's report, hooks, finish and the files it fetches. The host's gh shim no longer sends such a write again after a minute, so it fails at once. The cycle's calls under `timeout`, the container's gh, the relay's calls for it, and a `gh` an operator runs on the host keep the retry.
- The health check's `github` names its last failed call in tehas's words, one fixed line per kind of failure (`GitHub failed with a server error`, `GitHub could not be reached`, ...), not gh's text. `tehas status` shows the same line. The log of the poll, `tehasbot status` and tidy still quote gh's words.
- The action journal names the refreshing mark on and off a pull request `change-mark` and `change-unmark`, not `refresh-begin` and `refresh-end`. The poll's `journal:` lines and `store journal-open` show the new words. A row of the old words left open by the update is settled as before.
- A pull request's checks hold the newest run of each GitHub Actions workflow and event. A newer run of the same workflow and event, scheduled or re-run, now supersedes an older one, so a commit whose workflow failed once and passed in every run since reads passing, where it read failing forever. Two workflows with a job of the same name are still both counted, so a failing one is never hidden by a passing one, and a workflow's `push` run never hides its `pull_request` run. A re-run that is queued reads as pending. The workflows come from one read of the commit's workflow runs; when that read fails, the checks are not read that poll, and an App without `actions: read` is told so: "the App cannot read workflow runs (actions: read)". A check of any other App keeps the newest run of each check suite.
- `state/account-ids` keeps a GitHub App's bot under its whole login, `<slug>[bot]`, and a person or an organisation under its login, so an organisation and the bot of an app with its name each have their own pair. An account counts as a listed login of its own kind only. A file that keeps a known bot only under its bare slug, in a 1.x line or a `code-host` line, is not read: the dispatcher stops with 78 and names `console ids record`, which writes the pair under the bot's login when it holds the id GitHub gives the bot.
- A bot listed in `TEHAS_ALLOWED_LABELERS` no longer counts: only the millwright (the factory's own app, or the app `TEHAS_MILLWRIGHT_APP` names) is a listed bot. A bot listed bare there loses its approvals, with only doubted lines (`<login>#<id>`) in the log. The list takes logins only (a `[` is refused), and a bare name is now the key of a person or an organisation of that name, so a bot app's label events do not count for it, where 1.x folded the bot onto the bare name. This narrows who counts and fails closed.
- The MCP server (`tehas-mcp`) refuses a request whose id is an object, a list or a boolean as an Invalid Request (-32600, status 400, answered with the null id), as JSON-RPC 2.0 allows only a string, a number or null. Before, such an id was echoed back (#3201).
- The event subjects `plugin-<name>` and `annex-<name>` are reserved for that plugin and that annex: tehas raises no event under them in 2.x (#3294).
- Two settings name the adapters a factory works with: `TEHAS_CODE_HOST` for the code host and `TEHAS_TICKETS` for the ticket tracker. This release builds `github` alone for both, and a missing or empty setting means `github`. Any other value, `jira` among them, stops every command with 78.
- The analytics report leaves core (#3296). `tehas analytics report`, the file `live/analytics.json` that `tehasbot status` wrote at each poll, the dashboard's "Last 10 days" section and the MCP tool `factory_stats` are gone. A dashboard key of the MCP server is served three tools. `tehas analytics copy` and the tables stay.
- `state/sizes.jsonl`, which only the report read, is no longer written. The dispatcher's hold on a wide issue measures as before, under the same `TEHAS_SIZE_MAX_*` settings.
- `state/analytics.db` is at schema 8: `runs.cost`, `run_roles.cost` and the views `v_lead`, `v_daily` and `v_versions` go. A file of schema 4 to 7 is migrated in place and keeps every row. `tehas analytics copy --json` reports schema 8. The MCP tool `factory_session` no longer answers `cost`, on a session or on its roles.
- The factory floor leaves core (#3291). The 16-bit game view that was the front page, with its stations, work order, issue board, sample tickets and JSON export, and its breakroom game Buzzword Buster, is gone: `fun/index.html`, `game-view.js`, `game-view.css`, `game-data.js`, `brick-wall.js`, `fold-fit.js`, `sample-issues.js`, `theme.js`, `stages.js` and the four scene pictures. The game lives on as tehas-app/buzzword-buster.
- The front page `/` is the plain dashboard, in both designs. `/floor` sends a reader to `/` with a permanent redirect. The dashboard's canonical address is `/`, at `/` and at `/dashboard`, and it carries no structured data: the floor's SoftwareApplication block is gone.
- The dashboard shows the tehas version once, in its versions line; the manual's pages keep it in the footer.
- The dock, the host messages banner, the versions line and the epics list are on the dashboard now.
- `live/status.json` no longer carries `buzzwords`, and `tehasbot status` no longer reads every issue of the repository once an hour to count them. `state/buzzwords.at` is read by nothing.
- The themes no longer set the `--game-*` tokens.
- `tehas state unpack` and `tehas state pack` no longer leave their working directory behind when a TERM, HUP or INT comes the moment it is made.
- One change is on purpose: a TERM, HUP or INT that comes after a pack or unpack has finished with its directory now ends the command with 128 and the signal's number, as the default does (HUP gives 129). Before, such a signal was dropped.
- LICENSE names the copyright holder, Jani Tarvainen. NOTICE names Jani Tarvainen and Trail Openers Oy.
- The pixel design no longer ships the Topaz typeface: it draws in Courier New or the browser's monospace face, and the footer no longer credits Topaz.
- The sessions snapshot and the plain dashboard now call the pull request
  a run left by 2.0's word. A session line of `analytics sessions`, of
  `~/tehas/mcp/sessions.jsonl`, and the answer of the MCP tool
  `factory_session` carry `change`, the number of the change, where they
  carried `pr`; `prUrl` still links it. The dashboard's read-only list
  keys the pull request a start would have opened `change` too. The
  `pr` column of analytics.db keeps its name, as does the change's
  address on a history line.
- The 2.1 adapter's settings are reserved: `TEHAS_ADAPTER`,
  `TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
  `TEHAS_ADAPTER_UPSTREAM_CERT`, `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`,
  `TEHAS_PLUGIN_ORIGINS_<NAME>` and `TEHAS_ADAPTER_EGRESS_DENY`. A line
  that sets one of them, or `TEHAS_ADAPTER=on`, stops every command with
  exit 78 and says `adapter` is still being built, before any call to
  GitHub, Docker or git.
- The refusal of a reserved family row names the line the instance has,
  `TEHAS_PLUGIN_ORIGINS_FLOORPLAN` and not the template
  `TEHAS_PLUGIN_ORIGINS_<NAME>`, for the grants family as for the
  origins one.
- An unknown `TEHAS_` name in `instance.env` gives one warning per name on
  every load: `<NAME> is no setting tehas reads: nothing uses it; remove
  it from the instance`. The load never refuses for it, so a 1.4.x
  instance still loads.
- The README calls tehas 2.0 a beta, for testing before 2.0.0 and not for production, in place of an alpha.
- The contract prints the two merge rules it had never printed (a merged
  change may have no merge commit; shipped is what a merged pull request of
  this repository closed), says the store's schema as 35, and the tool
  names of the read-only MCP server, their argument names and the answer
  fields of their output schemas are pinned on the public surface, read from
  the server's own tool table.
- The state store migrates from schema 23 only, which v1.3.0 and later
  wrote. The steps for older schemas are gone, and a store older than that
  is refused with a line that says to install a v1.4 release first before
  anything is copied.
- The four events that had names and schemas but no raiser are raised now:
  `factory.limit-changed` when `tehas limit` or `tehas drain` writes
  another limit, `ticket.acted` when a start's claim or a planning turn's
  mark takes the issue its person asked for (an approval, a planning ask or
  a finish ask), `ticket.closed` when a close the dispatcher wrote lands,
  keyed on the site's own time of it, and `change.merged` when a cycle's
  report ends its line `merged`. Each is raised once, by the process that
  proved the fact, and written as one line to the log: the factory's
  `logs/dispatch.log` for the commands, the cycle's log and the poll's for
  the others. A claim or mark that fails raises nothing, and the next poll
  raises the act once; a close whose answer was lost is raised by the poll
  whose settle reads the ticket closed. Nothing is pushed to another
  program.
- The poll reads the edit history of an issue's body through the GitHub adapter, as its other reads of GitHub go. What the start rules judge is unchanged: every edit after the approval counts, and a history longer than 100 versions holds the issue as changed by `unknown`. A history whose parts do not agree, such as one with a version deleted from it, or one GitHub's answer leaves out or names an error at that issue for, now holds that issue alone the same way, instead of being read as it stood or ending the poll. An edit by a deleted account holds the issue as by `unknown`, as before. A call that fails, an answer that cannot be read, or an error GitHub names no one issue for, such as a repository the token can no longer see, still ends the poll, its line in tehas's words (`ERROR: unreadable edit history of #N: the site could not be reached`).
- The GitHub adapter reads and writes a renamed project as its own: where
  an answer names the project under its new name, the adapter asks once for
  the name GitHub gives with the repository's id and holds the answer to
  that, where that name has the configured owner. On an instance whose
  `TEHAS_REPO` still names the old name, the adapter no longer reads its
  own issues, comments and pull requests as unread after a write, and a
  blueprint search finds them. The dispatcher's
  poll, the plugin hooks, the preview sweep and the cycle's issue relay
  still compare the configured name: set `TEHAS_REPO` to the new name.
- The GitHub adapter asks the parents of several issues in one GraphQL question for each hundred, not one question an issue, so `tehas resume` and `tehas stop` spend fewer calls.
- A refine that links its new issue as a part of the original reads the new issue's parent first. A part already under the original is done with nothing sent; a part of another issue, in this repository or another, is never moved, and the poll says the link failed in `logs/dispatch.log` (#3202, #3220).
- A plan written onto its issue, and the "Replaces #n" line on a filed issue, keep the issue's tehas markers where they stand. 1.x replaced the whole body and lost them (#3223).
- A bot app named bare in `TEHAS_ALLOWED_LABELERS` no longer counts as a labeller: the list takes logins, and a bare name is a person's or an organisation's. The only bot that counts is the millwright (#3204).
- A GitHub rate limit that gh or GraphQL reports with no reset time now holds that budget out for a minute. Before, the factory could ask again at once and be refused again. A reset time or `retry-after` GitHub gives holds a budget at most an hour, and one already past holds the minute (#3378).
- With `TEHAS_BRANCH_CHECK` set, an idle poll reads the branch's check in one GitHub call again: one GraphQL question for the branch's head, its check runs, their workflow runs and the commit's statuses (was four calls). Where GitHub cannot answer it whole, or refuses part of it, the poll reads them one by one as before, and says the same lines.
- A write of the GitHub adapter confirms the repository it is about to
  change: one that is not this project's gets no pull request, status,
  comment, label or issue edit, and the write is refused as unread with
  nothing sent (#3432). A handle's first write asks GitHub one GraphQL
  question for this. The remote the adapter gives for a push is confirmed
  the same way: a repository whose name is under another owner gets no
  push remote, and the cycle's push stops before git is asked.
- The tickets read that names what closed an issue now also lists the
  merged changes of the project that close it, the way the shipped read
  does, so an issue closed by a commit keeps the change that merged in
  view (the shape of tehas-app/tehas-factory#947).
- `console pins check` and `console pins move` read the pinned tools'
  GitHub releases and tags through the code host's anonymous reads, the
  way `tehas update` reads its own project: no GitHub token is sent for
  those reads, and they spend the anonymous budget kept in the ledger.
  What a check and a move print is unchanged when the reads answer; when
  one of those two reads fails, its line now says
  `pins: cannot read <repo>: <what the code host answered>` in place of
  the old curl words.
- The tidy reads what closed its issues through the tickets port, by the rule `tehasbot status` uses. When that read fails, the line still starts `WARN: tidy: the read of what closed these issues failed:`, and the reason after it is the port's, in tehas's words, not gh's. A pull request of another repository no longer earns `tehas:shipped` from the tidy, as it no longer does from `tehasbot status`.
- The poll reads the issue queue through the forge ports instead of writing
  GitHub's queries itself. Nothing it decides changes. The queue's one large
  page is read as four smaller reads, so a poll's count of GitHub calls
  rises a little (an idle poll: 1 call before, 8 now) and its cost line
  counts them the same as before.
- The anonymous read of the release project keeps a journal line for
  what it sees of GitHub: when a read finds the site failing or its
  budget spent, one plain line says so on the command's error output,
  which the unit's journal keeps; a change told by one process is not
  told again by the next. When the ledger cannot be read or written the
  line says that too, once per process.
- A poll's queue read is tried once more when GitHub answers a bare 403, the one retry the queue lost when the read moved onto the ports; a 403 that names its permission (`Forbidden`) is still a refusal and is not tried again.
- A GitHub rate limit that gh reports as a 403, with the status first or the
  words on another line, or in capitals, now reads as a spent budget, not as a
  missing permission. Which writes the host's gh shim sends again is
  unchanged (#3398).
- A pull request comment that a comments retry recorded before 0.25.0 is handed to the cycle again, as an issue comment with its link; the runner had dropped it (#3570).
- A GitHub write that failed with a 5xx, a time-out or a reset, and whose
  error also names a rate limit, is kept as `unknown` and read before it is
  sent again. It no longer reads as a spent budget, which could send a
  comment or a label a second time (#3583).
- When the poll's tidy of closed issues cannot read what closed them, the failure that `tehas status` shows now names its kind, the same words as the status's fault list. The WARN line in the log is unchanged (#3638).
- The front page names the managing program what it calls itself: the
  health file's `checks.manager` can carry `name`, read from the new
  host setting `TEHAS_MANAGER_NAME` in `~/.config/tehas/env`, which the
  managing program writes beside `TEHAS_MANAGER_VERSION`, and the
  versions line shows for example `industry v1.0.2`. A manager that has
  not written the key still shows as `manager` (#3656).
- When the workspace's tests fail, `scripts/verify.sh` now prints cargo's per-test blocks and the failures list, capped at 200 lines, before the step line: the names of the failing tests are in the terminal output, not only in the log (#3665).
- When the gate's TMPDIR leak check fails, it now also prints the tree of each leftover directory (to depth three), so the surviving `TestDir` names say which test left the root (#3682).
- A command that asks GitHub now stops with exit 78 and names the shim when
  `TEHAS_HOME` is set but the instance's `shim/gh` cannot be run. It no
  longer falls back to the `gh` on `PATH`, which reached GitHub past the
  bot's token and the write log, unmeasured and exit 0 (#3694).
- When tehas cannot work out whether to start work on an issue, the failure
  says what it was trying to do instead of quoting a command.
- When the status snapshot cannot read its issues from GitHub, the host's
  record of failed calls now holds the kind the answer named instead of a
  kind read back out of the logged words. Five lines can now show where
  the reads of the status queue before showed `GitHub did not answer in
  time` for a timeout and `a call to GitHub failed` for the rest: a spent
  budget shows `GitHub's rate limit was reached`, an unreachable site
  `GitHub could not be reached`, a server failure `GitHub failed with a
  server error`, a refusal `GitHub refused the call`, and an answer that
  does not read `GitHub's answer could not be read`. A timeout keeps the
  line it had. The tidy's search keeps classifying from its logged words
  as before.
- The plain dashboard's empty queue line tells a person to run
  `tehas start <issue>` instead of naming a label to apply.
- A use of an approval now rests on a row that holds proof. A refresh, the
  retry of a cycle a provider outage parked, a refine, the millwright's
  finish, the poll's automatic finish and a cycle's start from the unit
  accept only an approval whose row holds the proof of its event or the
  host's own, and whose account stands on the list of accounts that may
  label at that moment.
- A retry or a refine of a parked cycle rests on the approval its own
  cycle started from, not on a newer one: the store copies the root's
  proof to the retry row, a retry row is no base of its own, and a row of
  no proof starts nothing. An approval recorded without the claim's event
  is no longer a base a cycle starts from: the issue waits for a person,
  and is told so once.
- A plan a turn drafted with no open points now starts only on a credited
  application of the planning label that its record of the start names. The
  record beside the issue holds the label event it rests on, the poll asks
  that credit again before a retry writes, and the dispatcher's start reads
  it back: a kept start whose application no longer stands is dropped and
  the session asks instead. The plan is also refused when the issue's
  labels could not be read whole, so the label that vetoes the write
  cannot hide from a cut read.
- `console label allowed` asks who applied a label the same way the poll
  does: from the issue's events on the timeline, whose events carry their
  ids, judged against the pinned labels. A read of the label events that
  names no ids grants nothing, and a label that is not pinned, or events,
  repository labels or pins that cannot be read, answers 2 rather than a
  refusal.
- The poll no longer writes label pins. A label with no pin in state/labels
  grants nothing, and with no pins at all the log says to run tehas labels.
- An issue the poll could not read, or that is missing from every list it
  read, is never taken as closed. Its cycle is not stopped, what it left is
  kept, and its planning session stays open. The poll says once why an issue
  it could not read is held, and decides the rest.
- An issue whose body edit history or edit record could not be read is held
  the same way, and the other issues start. A failure of the whole question
  of several issues still ends the poll.
- What a deleted issue, or one moved to another repository, left on the host
  stays until a person removes it with `tehas stop <issue>`. The poll never
  reads such an issue again, so it holds what it left without a log line.
- A planning session whose issue never carried `tehas:question` is ended by a
  person, by closing the issue.
- When the poll's decision ends in an error, only what ends work for a reason
  read that poll is applied: stops, removals of what a cycle left, closes of
  planning sessions and removals of containers no cycle holds. Nothing starts,
  no label changes and no comment is posted.
- The dispatcher's rules read an issue's text as GitHub holds it, and a start records the sum of that text with its form. An issue whose text the poll could not read waits, logged as `wait #N: its text could not be read`.
- The state store moves to schema 34 (`tehas update` migrates it): `approvals.body_form` says what an approval's sum sums. Every row of before has none, and a start after the update writes `raw`, the sum of the text as GitHub holds it.
- The state store moves to schema 35 (`tehas update` migrates it). A start on a label records the label event, the label and how far it used up the issue's label applications. A label applied at or before that time starts nothing again, even when a failed write left it on the issue or a cycle never ran.
- A start on `tehas:blocked` is recorded as `tehas:blocked`, not as `tehas:ready`.
- What a start uses up covers every granting label, `tehas:lean` and `tehas:classic` alike: after a start, a label applied before it starts nothing again, in the lean default and in classic mode.
- A start whose label event or time cannot be read again at the claim starts nothing.
- A cycle takes `needs-human-attention` off when the start answered it: the poll saw the label on a whole label list, or the start is an answer, a reply, an outage retry, or made by hand. Any other start that finds the label refuses to start, the log says why, and the label waits for an answer and a new approval.
- `tehas update` now holds when its hold file `state/update-hold` cannot be
  read. Before, only a missing file meant no hold and a file that was there
  but unreadable, such as a dangling link or one below a plain file, let a
  plain update run when a person meant to hold it. A file that is there is a
  hold whatever its text; only its absence lets the update through.
- The Rust workspace now asks for a 1.100 toolchain, the version `bootstrap.sh` already installs.
- The pinned Pi npm tree no longer ships cross-spawn 7.0.6, which
  carries a published advisory with a critical score (GHSA-ghv9-86vm-4v8m,
  fixed upstream in 7.1.0). Its lockfile now fixes cross-spawn 7.1.0.
- A failed read of one issue now ends the poll with one form of line,
  `ERROR: the issue #N could not be read`, then the step that needed
  it: `to see that it is still open`, `to see whether its cycle is
  done`, `before it is parked` or `before its planning turn`. Before,
  the poll printed three forms, and the one used at two steps did not
  say which read failed.
- `tehasbot status` reads the closed issues once per run, not twice. The
  shipped issues come from that read. A second read is made only when the
  first one fails or is cut, or when the last shipped read is older than
  the closed read's window (#3605).
- The cycle's end now builds the facts of an ended cycle as typed values in
  the same process, instead of writing them as JSON and reading that back.
  What the report decides is unchanged, and `tehas-cycle report
  <facts.json>` reads the same file shape as before (#3662).
- A cycle's start, its supervision and its report read the issue through the
  tickets and blueprints ports, as the rest of the host does. The attach
  program is given the same two fields it reads, the text and how its author
  stands to the project (#3678).
- When an issue has changed since it was opened, each read of it asks GitHub
  one more question, for who last edited its text. A label, a comment, or an
  edit of the title or body changes an issue, so in practice this is every
  real issue. The question is asked at supervision, at the start's read of the
  text, at the start's fallback read for images when it is run by hand with no
  attach program, which has no text read, and at the report's read of the
  text for a develop timeout's note. An issue never changed since it was opened skips it. On a
  changed issue supervision asks GitHub at least 4 questions, the start's text
  read 2, the fallback read 2 and the report's text read 2. A failed question
  fails the read it is part of.
- Before a cycle starts, it reads the issue's labels once more, through the
  tickets port, after the issue is found open. A read that fails refuses the
  start, as a read of the number that fails does.
- A cycle that could not ask GitHub what its number is now names the failure
  in the ports' words in its journal line, such as `the site failed; it may
  have been sent`, where it named gh's exit status before. A time-out still
  reads `no answer within 60s`.
- Supervision no longer asks again when the read of the issue's number is
  not found, signed out, forbidden or refused. It refuses after one try, with
  `refuse #<issue>: GitHub's answer for it could not be read` in its journal
  line, or `refuse #<issue>: it is a pull request, not an issue the factory
  works on` for a pull request. It still asks up to 3 times when GitHub fails
  or does not answer in time. Before, every failed read was asked 3 times and
  then refused with `GitHub could not be asked what the number is`.
- Run by hand with no attach program, a start on a pull request's number now
  fails its fallback read for images. It stops with `the issue could not be
  read for its images`.
- An answer that gives the issue's state in capitals, `OPEN` or `CLOSED`, is
  now an answer that could not be read. GitHub's REST read never gives one.
- With no attach program, a start run by hand looks for attachment links in
  the issue's text alone, no longer in its title too.
- A number that names nothing is still refused as a read GitHub refused: the
  start asks what the number is before it says so, and a pull request is
  still said as one.
- A failed read of the issue at a start is kept as one line in
  `work-<issue>-<stamp>.jsonl.err`: `tehas work: the read of the issue:`
  and the outcome's words, in place of gh's own words. An
  answer that names no title is said as a failed read of the issue's text.
- An idle poll makes six GitHub calls, not eight. It no longer reads the
  control issue again beside the open issues, where the poll already reads
  it (#3792).
- Comment approval, off by default: with `TEHAS_COMMENT_APPROVAL=on`, a person
  on the allowed list can start an issue with a comment, when no label event of
  an allowed account credits the start. The comment's whole text is the one line
  `Start #<number> on <sum>`, with the issue's number and the sum of its title
  and its text as written, hidden notes included, filled in, a period at the
  end or none, and nothing else: any other
  text, a quote or a second line approves nothing. The line must not be
  indented: only up to three plain spaces may stand before it, and a line that
  starts with a tab or with four or more spaces approves nothing. The comment
  counts only on an issue that carries `tehas:ready` or `tehas:blocked`,
  applied by any account.
  When tehas refuses an approval comment, its reply on the issue gives the line
  to copy with the number and the sum filled in. The newest such comment by an
  account on the list stands; a comment edited after it was written approves
  nothing, and a comment that started a cycle never does again: before the cycle
  starts, tehas posts a comment naming it, and the state store keeps the
  comment's id, so a copy of the store put back cannot use it twice. A start
  whose naming comment cannot be posted does not run. An issue whose comments
  cannot be read waits for a later poll with its label on. Every start of the
  issue spends the comments written before it. The start is recorded as the person's,
  the same as a label's: a row of how `approved` carries the proof `event` when
  it rests on a label event, `comment` when it rests on an approval comment, and
  how `host` carries `host`; the retry row after a provider outage copies the
  proof of the row it rests on, and only a row whose proof stands starts a cycle
  or is rested on. Off, the poll reads no comments for approval and behaves as
  before: a comment approves nothing.
- A GitHub rate limit that answers tehas's own curl calls with a 403 now
  reads as a spent budget, not as a missing permission. This covers
  `tehas setup`, `tehasbot github-token` and `console pins`. A 403 whose rate
  headers say the budget is spent, or that names a time to wait, now says
  `the budget is spent until later`. A 403 with budget left still says
  `this actor may not do this`.
- On a read-only instance, a directory of start records that cannot be read
  now ends the poll before it does anything. Before, it read as no records,
  so the same issue could start again on every poll. A directory that is not
  there still means no start is on record.
- When `state/account-ids` cannot be read, the dispatcher no longer knows its
  own questions by the bot's login. No answer counts on that poll: the
  questions are skipped, a parked issue whose Retry would be read is held,
  and the log says the bot's user id cannot be read. A file that is not
  there still leaves the bot known by its login, as before the first record.
- `tehas-cycle finish` now exits 78, not 1, when `TEHAS_ALLOWED_LABELERS`
  names no account. `TEHAS_MILLWRIGHT_LOGIN` alone does not count. The line
  on standard error is the same, and it comes before any call to GitHub.
  The command also reads the recorded user ids from the `--home` it is given,
  never from `TEHAS_HOME`. Its own check and its list of open pull requests
  both use them. Before, the list read `TEHAS_HOME`: with it unset, finish
  could miss an allowed person's open pull request and open a second draft.
  When `state/account-ids` under `--home` cannot be read, finish now exits 78
  before any call to GitHub. A readable file under `TEHAS_HOME` does not
  hide that.
- The control issue is no longer exempt: `tehas:ready` on it starts a cycle, `tehas:plan` on it opens a planning turn, an answered retry on it starts again, the poll labels it like any other issue, and `tehas refresh --pr` reads a pull request that closes it like any other. The start code `control-issue` is not given from 2.0; it stays reserved until 3.0 (#3872).
- `tehas labels` makes no more `tehas:pause`: the label does nothing in 2.0,
  and its name goes from the public surface in 3.0. A pause is this host's
  flag, which `tehas pause` writes and `tehas resume` removes (#3905).
- `tehas config set TEHAS_MAX_CYCLES=N TEHAS_SLICE_CONTAINERS=N` changes the counts of a running factory. It checks every value, the settings as they will be and the slice's room before it writes, keeps every other line of `instance.env`, and asks for a poll. A raise of `TEHAS_SLICE_CONTAINERS` that would lower the container ceiling while a cycle runs is refused with 75 and writes nothing. Nothing running is stopped. It writes plain lines only: when `instance.env` sets a count on more than one line or inside a larger command, it refuses and writes nothing, and you edit the file by hand.
- `tehas status --json` has `capacity`: the counts the last poll ran under and one container's memory ceiling. `tehas status` shows them on a `counts` line, and `tehas api` lists the feature `config-set`.
- `tehas setup` now stops with an error on an `instance.env` or `~/.config/tehas/env` that is not UTF-8 text, and leaves it as it was. Before, it read such a file as empty.
- Pause is the host flag alone: `tehas pause` and `tehas resume`. The control issue is gone and `tehas:pause` pauses nothing: `TEHAS_CONTROL_ISSUE` is no longer read, a line of it loads with a warning and is dropped, `tehas setup` makes no control issue: `--control-issue` is accepted and ignored, and the flag goes in 3.0. The old control issue is an ordinary issue.
- When `state/account-ids` is there but cannot be read, a start with an
  approval now stops with exit 78 before GitHub is asked. One line in the
  start's log says what cannot be read and how to repair the file, and the
  factory's line says `state/account-ids cannot be read`. `tehas work`
  posts no comment of its own for it. Before, a start whose issue names a plugin's files went on
  without them.
- On a read-only instance, the poll's status snapshot (`tehasbot status`)
  now logs `WARN state/read-only cannot be read` in the dispatcher's log
  when the start records cannot be read, and the dashboard lists no
  read-only start. Before, it listed none and said nothing.
- The plugin gate and the MCP server answer 431 to a request head over 8 KB. Before, a head that ended just past the limit was served.
- The pinned Pi npm tree no longer ships minimatch 11.0.3, which
  carries three published advisories (worst 8.7: GHSA-cf2h-pxjq-68xw,
  GHSA-c859-jr93-m5j4, GHSA-hqmv-qgp3-jx75, fixed upstream in 11.0.8),
  or ws 8.22.2, which carries one (GHSA-37g9-w4hg-h9qr, fixed upstream
  in 8.23.0). Its lockfile now fixes minimatch 11.0.8 and ws 8.23.1.
  Pi's packages declare minimatch with an exact pin at 11.0.3, so a
  plain npm update cannot move it: the tree pins it with an npm
  override, as it already does for cross-spawn. One more package moves
  with minimatch: @isaacs/nonrecursive-glob-match, from 1.0.3 to 1.1.0.
  No ignore entry in osv-scanner.toml.
- The README calls tehas 2.0 a release candidate, for a last test before
  2.0.0 and not for production, in place of a beta.
- `tehas setup` makes no control issue: no issue is created on the repository, and `--control-issue <n>` changes nothing: it is parsed, warned of once and ignored. The flag goes in 3.0 (#3872, #3911).
- install.sh reads the old control issue under the dispatcher's hold, before it copies any program of the new release, and carries a live pause to the host pause flag, saying so; `tehas resume` lifts a carried pause. The read has its once per host: the marker of the read stands whether or not a pause was found, so a second install reads nothing. An issue that is not there, and a setting that names no issue, can hold no mark: they are marked and passed over, so a deleted issue never blocks updates. A read that fails stops install.sh with 69 and writes the host pause flag first (fail closed): nothing is copied, so the old programs and the old dispatcher, which still honours the labels, stay in place and no new cycle starts; the next run reads again.
- A dry dispatch poll no longer posts the comment-approval reply on an issue: a dry run writes nothing to GitHub, as it never did for the poll's other writes (#4022).
- An issue whose comment count on GitHub disagrees with its list of comments is no longer held on every poll. The poll reads the comments until the list ends, instead of trusting the count (#4026).
- The open pull request read reaches the 5000 open pull requests the manual names. Before, a repository with more than 1000 of them ended every poll with a failed read; the poll and the cycle's finish now read the same list whole, so a started cycle does not refuse at it, and a longer list still ends the poll as the manual says.
- Comment approval: a comment that names an approval is always checked for an edit, so an edit made in the same second the comment was written is caught and the comment approves nothing.
- The relay refuses a title or body from a cycle that reads as the factory's used-approval mark.
- An operator's `tehas pause` taken while the update's carry holds the host after a failed read of the old control issue is no longer lost when the carry reads again: the hold owns its flag, a clean re-read takes off only a hold the update still owns, and a pause taken over the hold writes a flag of the operator's own (#3931).
- An update no longer carries a pause over when the operator's `GH_TOKEN`
  names an account that cannot see the repository: such a token's 404 is a
  refused read, not a missing issue, so the update holds the host, says the
  control issue could not be read, and reads again on the next run.

### Adopter action

Coming from 1.4.x, upgrade a host's factories and their programs together:

- Check `instance.env` against "What 2.0 does with a setting" in the contract, and fix every line 2.0 refuses.
- Take `tehas:ready` and `tehas:plan` off the old control issue, see that no answered retry waits on it, and leave it open. If it has `tehas:pause`, run `tehas pause`.
- Run `tehas update`, then `bootstrap.sh user`.
- When `state/pause-carried` exists, take the `TEHAS_CONTROL_ISSUE` line out and close the old control issue.
- Check `tehas status`, and run `tehas resume` when the host should work. After a stop with 69, fix the network or the token and update again.
- Approve again each issue you want worked. Answer a question by a reply comment or `tehas answer`.
- An alert on the old lines for a failed read of one issue must match the new form: `could not be read` catches each. Other failed-read lines changed too: match their new words or drop the alert.

Coming from a beta, read the rc.1 notes first.

Run `tehas update`, which migrates the store to 2.0's schema, 35. Answer a stopped cycle or a planning question by a reply in a comment, or through `tehas answer`: ticking a box does nothing now. A program that ticked boxes for a person moves to `tehas answer`, and reads the choices with `tehas question`. A program that counts retries by `how` reads `reply` beside `answer`.

A program that reads the analytics copies, or an MCP client, reads and filters by `offered` where it read `pr`. A program that reads the analytics copies and compares counts of `runs.outcome` across the update sees the four moves from then on: runs that counted as `parked` now count as `stopped` or `failed`, and parked runs that counted as `merged` or `stopped` now count as `handoff`, `failed` or `parked`.

A program that reads `tehas history` or `tehas export` sees a line for each refused, stopped and lost start, which it did not see before, and a work line may have no `status`. One that counts runs from the history counts these too; one that keys lines on their cursor reads `recorded` on a lost line and takes it in the order it was written.

A program that reads many factories can key a cycle on `cycle` together with the factory and its `store`, and decide on `end` in place of `outcome`, once `tehas api --json` lists `cycle-ids`.

Nothing to do. A `tehas:all-hands` label left on a control issue does nothing; delete it on GitHub if you like. `~/tehas/state/all-hands.ignored` is left on the host where an earlier version wrote it; remove it when you like. A program that read `allHands` or checked `features` for `all-hands` finds them gone.

Take `TEHAS_MILLWRIGHT_MAX_RETRIES`, `TEHAS_MILLWRIGHT_FEED` and `TEHAS_MILLWRIGHT_MAX_FEEDS` out of `instance.env` if it sets them. A millwright that applied `tehas:ready` to retry a cycle asks a person instead, or runs `tehas start` for a signed-in person.

None. The state store migrates to 2.0's schema, 35, at the next `tehas update`; its step to schema 28 makes this change. A program that reads the store's approval or planning views, or filters runs by `how`, reads `millwright` and `millwright_refused`.

Take any `prototype=` pair out of `TEHAS_ISSUE_TYPES` in `instance.env`. You can delete the `tehas:prototype` label from the product repository, or leave it.

Take any `TEHAS_SPEC_PIPE` line out of `instance.env`.

None: `tehas update` migrates the store and rewrites `state/account-ids`. A tool that edits `state/account-ids` by hand writes the new form.

Upgrade a host's factories and the programs that run them together, from 1.4.x. Before the update, check `instance.env` against "What 2.0 does with a setting" in the contract, fix every line 2.0 refuses, then run `tehas update`, which migrates the state store to schema 35 and analytics to schema 8. A program that reads the factory reads "Changed in 2.0" for each change it is named a reader of. A program that starts work for a person runs `tehas start` for that person, and a script that called `tehasbot refresh --pr N` calls `tehas refresh --pr N`.

A program that copies `state/analytics.db` and reads it pins 2.0's schema: `user_version` 8, and `console/analytics/src/schema.pinned` of this release. It no longer finds `samples.watts` or `runs.contractor_id`.

None. A script that matched gh's words or `HTTP <status>` in these lines matches the fixed lines.

None. A script that matched `HTTP <status>` or curl's words in the error lines of these commands matches the fixed lines.

Remove `TEHAS_RELEASE_REPO=tehas-app/tehas` from `instance.env` or name `tehas-app/tehas-factory`. On a host that updates from its checkout, point its `origin` at the new name. Point clones, links and a pinned schema `$id` at the new name: the old one stops redirecting when it is reused.

A program that reads `question.asked_at` from `tehas question <issue> --json` reads `question.askedAt`. A program that follows every question keeps the greatest `id` it has seen and calls `tehas question --after <id> --json`, after it finds `questions` in the `features` of `tehas api --json`.

A plugin that asked `hook:after:work` asks `hook:after:change.offered` and puts its hook at `after:change.offered`. A `TEHAS_PLUGIN_GRANTS_<NAME>` line that granted `hook:after:work` grants `hook:after:change.offered` for the plugin's commit.

Run `tehas update`, which migrates the state store to schema 35. A program that reads `how` (in `tehas history`, `tehas export` or the analytics) reads `approved` where it read `label`, and one that filtered by `label` filters by `approved`. A program that kept a question's `id` from `tehas question` or `tehas answer` as a comment id keys it as the store's number from now on: the numbers of 1.x name comments and do not match. A program that copies `state/analytics.db` pins the new schema, `user_version` 8 and `console/analytics/src/schema.pinned` of this release, and reads `offered` where it read the outcome `pr` and `change_share` where it read `v_versions.pr_share`. No old word is kept as an alias.

Run `tehas update`, which migrates the state store to 2.0's schema, 35: `state/tehas.db` holds no `retry-tick` after it. `state/analytics.db` takes no step of its own for this; its runs say `reply` from the first analytics run after the update. A program that filtered or counted runs by `how` `retry-tick` reads `reply` instead.

Take any `TEHAS_PROTOLAB_URL`, `TEHAS_PROTOLAB_ZIP_URL`, `TEHAS_PROTOLAB_ZIP_HOSTS` or `TEHAS_PROTOTYPE_FILE` line out of `instance.env`. `tehas update` stops and removes the Protolab's units and removes `~/tehas/protolab`, `live/protolab.json` and `logs/protolab.log`. `tehas status --json` no longer gives `prototypes`. A proxy in front of the host can drop `lab` from the names it sends to the edge router. A DNS name `lab-<n>.<domain>` is now `item-<n>.<domain>`.

None to keep tehas running: an install removes the old files. `/` now shows the factory floor where it showed the business page, and a link to `/business` answers 404: point it at `/`. A build that takes rules from `business.css` takes them from `pages.css`.

Before you update a host to 2.0, run `cargo xtask config-check --settings <instance dir>` in a checkout of the 2.0 release, fix every `fail` line, and run it again until it passes. Add `--env ~/.config/tehas/env` so it checks that file too, and take a `GH_TOKEN` line or a renamed setting out of it.

Run `tehas update`: it stops and removes `tehas-energy.service` and the last `live/energy.json`. Then take `TEHAS_ENERGY`, `TEHAS_ENERGY_URL` and `TEHAS_ENERGY_SOURCE_URL` out of `instance.env` and `~/.config/tehas/env`.

Remove `TEHAS_WORK_DESCRIBE`, `TEHAS_WORK_FILES`, `TEHAS_WORK_ZIPS` and `TEHAS_WORK_COMMENTS` from the instance. An instance that set `TEHAS_WORK_FILES=on` without `TEHAS_WORK_IMAGES=on` now gives a cycle no directory unless a retry has comments.

Run `tehas update`: it stops and removes `tehas-top.service` and the last `live/top.json`. Then take `TEHAS_TOP` out of `instance.env`.

Run `tehas update`. Then take any `TEHAS_OUTSOURCE` and `TEHAS_OUTSOURCE_*` lines out of `instance.env`.

Run `tehas update`: it removes the last `live/panels.json`. Leave `~/tehas/state/panels.json` in place: 2.0 no longer reads it, and the 2.1 `panels` plugin migrates its pages into its grant.

Take any `TEHAS_REVIEW` and `TEHAS_REVIEW_REPO` lines out of `instance.env`. Run `tehas update`: it removes the review units.

Take any `TEHAS_WIKI` line out of `instance.env`. `tehas update` stops and removes the wiki's units on a host that has them.

The wiki's builds in `~/tehas/wiki` are left in place, and nothing reads them any more. Delete the folder when you like.

None. A host whose gh is signed out keeps updating from a public repository. A host whose gh fails on GitHub's side no longer falls back to the public address: run the update again.

None: `tehas update` migrates the store, and the poll adopts the rest.

None. A program that reads the poll's or a cycle's lines for "may have been sent" no longer sees it for a gh that is signed out.

A program that reads `checks.github.last` in `live/health.json` reads the new lines. The lines written before the update stay until they leave the ten-minute window.

`tehas update` records the ids again and settles the file. A factory whose `state/account-ids` still keeps its bot, or the millwright, under the bare slug (`tehas-app 123` or `code-host tehas-app 123` for the app `tehas-app[bot]`) stops with 78 until `console ids record` (or `tehas update`) is run. If the record stops because the bare pair holds another id than the bot's, and that pair was the bot, run `tehas update --accept-id <slug>[bot]`.

A factory that relied on a bot listed bare in `TEHAS_ALLOWED_LABELERS` to approve loses those approvals. If that bot should approve, it can only as the millwright (`TEHAS_MILLWRIGHT_APP`, in `host/docs/operating.md`); otherwise take it out of the list.

Nothing is required: an instance without the two lines loads as before. An instance that names its adapters writes `TEHAS_CODE_HOST=github` and `TEHAS_TICKETS=github` in `instance.env`.

A person who read `tehas analytics report` fetches the copy with `tehas analytics copy` and reads it elsewhere. An MCP client stops calling `factory_stats`. A program that reads the analytics copies pins schema 8, reads no `cost` column and works out what the views gave from the tables. An MCP client reads no `cost` from `factory_session`. `~/tehas/live/analytics.json` and `~/tehas/state/sizes.jsonl` are read by nothing and may be deleted.

During the update, `/` answers 404 until the docs container is recreated, which `tehas update` does in its `docs --force-recreate` step and a person does by hand with the `docs` line of "Rolling back tehas" in the manual's page The host. Point a link to `/floor` at `/`. A program that read `buzzwords` from `live/status.json` stops: the field is gone. `~/tehas/state/buzzwords.at` may be deleted.

A program that read a session line's `pr` number (the sessions snapshot
or `factory_session`) reads `change`, the same number under its new
name. `prUrl`, the history line's `pr` address and the analytics copy's
`pr` column are unchanged.

A host on v1.3.0 or later (store schema 23) updates directly. An older one
installs any v1.4 release first, and this one after: the store refuses an
older database and installs nothing.

A factory that relied on a bot listed bare in `TEHAS_ALLOWED_LABELERS` to approve makes it the millwright or takes it off the list. If `tehas update` stops because a bare pair holds another id and that pair was the bot, run `tehas update --accept-id <slug>[bot]`.

A host that ran with a missing or unrunnable `~/tehas/shim/gh` under
`TEHAS_HOME` must repair the shim before commands that ask GitHub work
again: rerun `install.sh`, which writes it. Commands that ask GitHub now
stop instead of using the `gh` on `PATH`.

An approval given before this update holds no proof. It starts no new
cycle, and a cycle it started gets no refresh, outage retry, refine or
automatic finish: each stops and waits for a person. Approve again each
issue you want worked. A start by hand with `tehas start` is exempt.

With the default settings the millwright is the factory's own app, and its
own `tehas:ready` or `tehas:plan` is never the millwright's. An epic grant
through the millwright (`TEHAS_MILLWRIGHT_EPICS=on`) now needs a second app
as the millwright: set `TEHAS_MILLWRIGHT_APP` to its login.

If the log says there are no label pins, or that a label has no pin, run
tehas labels.

A host built by hand, without bootstrap.sh, needs Rust 1.100 or newer; a bootstrapped host has nothing to do.

After updating, run `bootstrap.sh user` as the tehas user. The update
prints `later: <checkout>/bootstrap.sh user` because versions.env
changed with the lockfile: that run moves the installed pi tree to the
new one. Until it runs, `tehas update --check` says Dependencies: NOT
OK.

This covers only the lines for a failed read of one issue. A log alert
that matched one of these old lines must match the new form instead:

- `ERROR: whether #N is still open could not be read`
- `ERROR: whether the issue #N is closed could not be read`
- `ERROR: the issue #N could not be read`, with nothing after it

An alert on `could not be read` still catches every such line.

- If an alert or a script matches `GitHub could not be asked what the number
  is` to find an issue number that was not found or not allowed, match
  `GitHub's answer for it could not be read` too.
- If an alert or a script reads gh's words from
  `work-<issue>-<stamp>.jsonl.err`, match the line `tehas work: the read of
  the issue:` instead.
- If a script runs `tehas work` by hand on a pull request's number with no
  attach program, expect it to stop with `the issue could not be read for its
  images`.

- A script that runs `tehas-cycle finish` and reads its exit code: treat 78
  as a missing setting. Set `TEHAS_ALLOWED_LABELERS` to at least one account,
  and make `state/account-ids` under `--home` readable.

A `tehas:pause` label left in the repository does nothing and can be deleted
by hand: `gh label delete tehas:pause --repo <owner>/<name>`.

To run more cycles on a machine that grows: grow the machine and check that the slice shows the new size, then run `tehas config set`. A program that renders `instance.env` for a factory writes both counts itself, or its next push takes back what the command set.

Keep the `TEHAS_CONTROL_ISSUE` line in `instance.env` until an update has finished without error (`state/pause-carried` exists): the update's carry of a live pause reads it once. Then the operator of an instance takes the line out themselves: tehas does not take it out, and until the line is gone every command warns that it is no longer read. A `tehas:pause` left on the old control issue no longer pauses. The update carries a pause left as the `tehas:pause` label on the control issue to the host flag. To be safe, run `tehas pause` on the host before updating if the label is on, and check `tehas status` after. `tehas resume` lifts the flag. A `tehas:ready`, `tehas:plan` or an answered retry left on the old control issue starts work on it: the issue is an ordinary issue from 2.0. Before updating, take `tehas:ready` and `tehas:plan` off it and see that no answered retry waits on it, and leave the old control issue open until the carry has read it. After that update has finished without error (`state/pause-carried` exists), close the old control issue and delete the `tehas:pause` label on GitHub if you like. `tehas status --json` keeps `paused.label` through 2.x with the value false: `paused.local` is the switch that holds the factory; the name goes in 3.0.

- After updating, run `bootstrap.sh user`: the pin of the pi lockfile
  in `host/versions.env` moved with it, and until the run
  `bootstrap.sh check` says the pi tree is not the pinned tree.

- Keep `TEHAS_CONTROL_ISSUE` in the instance until an update has finished without error, then remove it. Drop `--control-issue` from any command line that still passes it to setup.

Plan the move to 2.0. tehas 1.4.x and tehas-obeya 0.6.x get security fixes
only for 30 days after the trio's finals, then support ends. The trio is the
2.0.0 release of tehas, tehas-industry and tehas-obeya. `SECURITY.md` says so
under "Supported versions".

Keep the `TEHAS_CONTROL_ISSUE` line in `instance.env` until an update has finished without error (`state/pause-carried` exists): the update's carry of a live pause reads it once. Then you may take it out. After updating, check `tehas status`: a pause left only on the old control issue is carried to the host flag, and `tehas resume` lifts it when the host should work. If the update stopped with 69, fix the network or the token and update again, or let the host skip the read by making the marker of the carry's once by hand: an empty `state/pause-carried` file in the state directory, mode 0600, as the carry writes it. The marker skips the carry for good: before making it, look at the old control issue for a `tehas:pause` label and run `tehas pause` first if it has one. Run `tehas resume` after checking.

If you watch the host's log for failures, an alert that matched the old `gh repo view failed` or `gh issue list failed` lines no longer matches: a failed read of an issue now says what tehas was trying to do. Match the new words, or drop the alert.

If `tehas status` shows a pause by `tehas update` after updating, run `tehas resume` when the host should work. A hold written by an update from before this release names no owner and stands until you do.

## v2.0.0-rc.2 (2026-12-02)

The second release candidate of tehas 2.0: fixes to comment approval, to the read of an issue's comments and to the read of open pull requests. A release candidate is for a last test on a factory you can watch.

### Changes

- Comment approval: an edit made in the same second as the comment is caught, and the comment approves nothing. The relay refuses a cycle's title or body that reads as the factory's used-approval mark.
- A dry dispatch poll no longer posts the comment-approval reply (#4022).
- An issue whose comment count on GitHub disagrees with its list of comments is no longer held on every poll. The poll reads the comments until the list ends (#4026).
- The open pull request read reaches the 5000 the manual names. Before, more than 1000 ended every poll with a failed read. A started cycle's finish no longer refuses at it.

### Known issues

- A `tehas pause` run after an update's failed carry is lost on the next clean carry (#3931).
- A token that cannot see the old control issue reads as no pause, so the update's carry can pass over a live pause (#4083).
- A live poll can post the comment-approval reply again on a later poll (#4022, still open).
- A multi-line private key can show in the MCP log read and search, which mask line by line (#4019, #4031, #4093).
- `tehas state unpack` can lose this host's token when moving a later token fails (#4102).
- A factory near 5000 open pull requests makes up to 50 page calls a poll, and the read has no time limit (#4072).
- A run's analytics events can be lost for good when storing them fails after the status file is written (#4082).
- `tehas stop` on a read-only instance succeeds while writing nothing (#3653).
- Read-only mode is not yet seen on a host.
- Past 200 issues the queue shows the 200 most recently changed, and a cut read can lose a closed event (#3912).
- An idle poll reads the repository's labels twice (#3821).

#3931 and #4083 block the final release. An rc.3 is to fix them.

### Adopter action

Coming from rc.1: none. Update and check that `tehas status` shows the host as you left it.

Coming from beta.4, read the rc.1 notes first: take `tehas:ready` and `tehas:plan` off the old control issue before updating, keep the `TEHAS_CONTROL_ISSUE` line until `state/pause-carried` exists, and run `bootstrap.sh user`.

Coming from beta.3 or earlier, read the beta.4 notes first. Coming from 1.4.x: 1.4.x gets security fixes for 30 days after the trio's 2.0.0 finals (`SECURITY.md`). Check `instance.env` against "What 2.0 does with a setting" in the contract, and upgrade a host's factories and their programs together.

The full list is in Unreleased in CHANGELOG.md.

## v2.0.0-rc.1 (2026-12-02)

The first release candidate of tehas 2.0: pause is the host flag alone and the control issue is gone. A release candidate is for a last test on a factory you can watch.

### Changes

- Pause is the host flag alone: `tehas pause` and `tehas resume`. The old control issue is an ordinary issue: `tehas:pause` on it pauses nothing, and a label or an answered retry on it starts work. `TEHAS_CONTROL_ISSUE` only warns; `tehas setup` ignores `--control-issue`.
- The update carries a live pause on the old control issue to the host flag, once. A failed read pauses the host and stops `install.sh` with 69.
- `tehas config set TEHAS_MAX_CYCLES=N TEHAS_SLICE_CONTAINERS=N` changes the counts of a running factory.
- When `state/account-ids` is there but cannot be read, a start with an approval exits 78 before GitHub is asked.
- The pinned Pi npm tree takes minimatch 11.0.8 and ws 8.23.1, past four published advisories.

### Known issues

- `tehas stop` on a read-only instance succeeds while writing nothing (#3653).
- Read-only mode is not yet seen on a host.
- Past 200 issues the queue shows the 200 most recently changed, and a cut read can lose a closed event (#3912).
- An idle poll reads the repository's labels twice (#3821).
- A `tehas pause` run after an update's failed carry is lost on the next clean carry (#3931).

### Adopter action

Coming from beta.4:

- Before updating, take `tehas:ready` and `tehas:plan` off the old control issue and see that no answered retry waits on it. Leave it open until the update has read it. If it has `tehas:pause`, run `tehas pause` first.
- Keep the `TEHAS_CONTROL_ISSUE` line until an update has finished without error (`state/pause-carried` exists). Then take it out and close the old control issue.
- After updating, check `tehas status` for a carried pause, and run `tehas resume` when the host should work. If the update stopped with 69, fix the network or the token and update again. To skip the carry, see Unreleased.
- A leftover `tehas:pause` label does nothing: `gh label delete tehas:pause --repo <owner>/<name>` removes it.
- A program that reads `tehas status --json` reads `paused.local`: `paused.label` stays false through 2.x.
- Run `bootstrap.sh user`: the pi lockfile moved.
- To run more cycles, grow the machine and check that the slice shows the new size, then run `tehas config set`. A program that renders `instance.env` writes both counts.

Coming from beta.3 or earlier, read the beta.4 notes first. Coming from 1.4.x: 1.4.x gets security fixes for 30 days after the trio's 2.0.0 finals (`SECURITY.md`). Check `instance.env` against "What 2.0 does with a setting" in the contract, and upgrade a host's factories and their programs together.

The full list is in Unreleased in CHANGELOG.md.

## v2.0.0-beta.4 (2026-12-01)

The fourth beta of tehas 2.0: comment approval, four reads that fail closed, and fewer GitHub calls on an idle poll. Betas are a development step and are not recommended for anyone to run.

### Changes

- Comment approval, off by default. With `TEHAS_COMMENT_APPROVAL=on`, a person on the allowed list starts an issue that carries `tehas:ready` or `tehas:blocked` with the one-line comment `Start #<number> on <sum>`, the sum of its title and raw text, hidden notes included. Other text approves nothing and gets no reply. An approval comment refused as edited, used, or by an account not on the list gets one reply with the line to copy. The newest such comment by a person on the list stands, and each starts at most one cycle.
- The outage retry, refine and planning loops skip an issue the poll could not read.
- A cycle reads its issue through the ports. Supervision refuses at once when the issue is not found or not allowed.
- A failed read of one issue ends the poll with one line, `ERROR: the issue #N could not be read`, then the step that needed it.
- A 403 that spends the rate limit says `the budget is spent until later` in `tehas setup`, `tehasbot github-token` and `console pins` too.
- When the bot's id cannot be read, a question counts no answer that poll. A read-only poll whose start records cannot be read ends before any start.
- `tehas-cycle finish` exits 78 when `TEHAS_ALLOWED_LABELERS` names no account, or when `state/account-ids` under its `--home` cannot be read.
- An idle poll makes 6 GitHub calls, where beta.3 made 8: 7 with `TEHAS_ISSUE_TYPES` or `TEHAS_BRANCH_CHECK` set, and 8 with both. `tehasbot status` reads the closed issues once per run.
- The manual says the bot is the millwright by default. Its own labels never start an epic's parts.

### Known issues

- `tehas stop` on a read-only instance succeeds while writing nothing (#3653).
- Read-only mode is not yet seen on a host.
- Past 200 issues the queue shows the 200 most recently changed, and a cut read can lose a closed event (#3605).
- An idle poll reads the repository's labels twice (#3821).

### Adopter action

Coming from beta.3:

- Comment approval is off by default. To use it, set `TEHAS_COMMENT_APPROVAL=on`. Off, a comment approves nothing, as before.
- A script that reads the exit code of `tehas-cycle finish` must treat 78 as a missing setting: set `TEHAS_ALLOWED_LABELERS` and make `state/account-ids` under `--home` readable.
- An alert on `GitHub could not be asked what the number is` must also match `GitHub's answer for it could not be read`. A script that reads `work-<issue>-<stamp>.jsonl.err` must match `tehas work: the read of the issue:`.
- A script that runs `tehas work` by hand on a pull request's number with no attach program now stops with `the issue could not be read for its images`.
- An alert on the old one-issue read lines must match the new one. An alert on `could not be read` catches each.

Coming from beta.2 or earlier, read the beta.3 notes first. Coming from 1.4.x, stay on 1.4.x until 2.0.0.

## v2.0.0-beta.3 (2026-12-01)

The third beta of tehas 2.0. Approvals carry proof, the poll holds what it cannot read, and GitHub failures say what happened. Betas are a development step and are not recommended for anyone to run.

### Changes

Approvals and starts:

- Refreshes, retries, refines, automatic finishes and unit starts accept only an approval that holds proof, by an account that may still label.
- A start records its label event, so a label applied before it starts nothing again.
- A plan with no open points starts only on a credited planning label.
- A start on an issue with `needs-human-attention` refuses until the issue is answered and approved again.
- `console label allowed` reads the issue's timeline, as the poll does, and answers 2 when it cannot judge.

The poll:

- An issue the poll could not read, or that is missing from a list, is never taken as closed.
- When the poll's decision fails, only stops and removals apply.
- The poll no longer writes label pins.

Asking GitHub:

- A 403 rate limit reads as a spent budget (#3398).
- A failed write that names a rate limit is read before it is sent again (#3583).
- Commands stop with exit 78 when `shim/gh` cannot be run (#3694).
- The poll reads the queue through the ports. A poll with no work now makes 8 GitHub calls, where it made 1.

What tehas says:

- Decide, tidy and status failures say what went wrong (#3526, #3638).
- The front page names the managing program (#3656).

Running and building:

- `tehas update` holds when its hold file cannot be read.
- A comment a retry recorded before 0.25.0 reaches the cycle again (#3570).
- The workspace asks for Rust 1.100. The Pi tree takes cross-spawn 7.1.0 for a published advisory.
- More shell tests are now Rust tests: plan turns, the product check and init, and the settings rules.

### Known issues

- `tehas stop` on a read-only instance succeeds while writing nothing (#3653).
- Read-only mode is not yet seen on a host.
- Past 200 issues the queue shows the 200 most recently changed, and a cut read can lose a closed event (#3605).
- An issue whose edit history cannot be read can still fail the whole poll during an outage retry or a refine (#3786).

### Adopter action

1. Run `tehas update`. It migrates the state store from schema 33 to 35 and keeps a copy of the old store in `~/tehas/state/backup/`.
2. Check that `tehas state check --json` prints `schema` 35.
3. Approve again each issue you want worked. An older approval holds no proof and starts nothing. A cycle it started gets no refresh, outage retry, refine or automatic finish. `tehas start` by hand is exempt.
4. Run `bootstrap.sh user` as the tehas user. Until then `tehas update --check` says Dependencies: NOT OK.
5. If the log says there are no label pins, or that a label has no pin, run `tehas labels`.
6. A host that shares its GitHub rate limit with other tools should expect 8 reads for each idle poll, not 1. `TEHAS_POLL_BUDGET` needs no change: it counts time and writes, not reads.

Also:

- With default settings, an epic grant through the millwright needs `TEHAS_MILLWRIGHT_APP` in `instance.env`.
- If `~/tehas/shim/gh` cannot be run, rerun `install.sh`.
- To clear what a deleted or moved issue left on the host, run `tehas stop <issue>`.
- A host built without `bootstrap.sh` needs Rust 1.100.
- A managing program may set `TEHAS_MANAGER_NAME` in `~/.config/tehas/env`.

Stay on a 1.4.x release until 2.0.0.

## v2.0.0-beta.2 (2026-11-29)

The second beta of tehas 2.0. The theme of this step is the GitHub
adapter: reads that still built the gh command by hand now ask the typed
ports, and their answers and failures speak tehas's words. More of this
work follows in the next beta. Betas are a development step and are not
recommended for anyone to run.

### Changes

- The tidy reads what closed its issues through the tickets port, by the
  rule `tehasbot status` uses; when that read fails, the line says the
  port's reason in tehas's words, not gh's. A pull request of another
  repository no longer earns `tehas:shipped` from the tidy.
- The read that names what closed an issue now also lists the merged
  closers, and the adapter asks the parents of many issues in one
  GraphQL question for each hundred, so `tehas resume` and `tehas stop`
  spend fewer calls.
- A write of the adapter confirms the repository it is about to write
  to; a renamed project is read and written as its own; the anonymous
  read of the release project keeps a journal line, and a host whose gh
  is signed out keeps updating from a public repository.
- A rate limit reported with no reset time holds that budget out for a
  minute instead of asking again at once.
- A plan written onto its issue and the `Replaces #n` line keep the
  issue's tehas markers; a refine that links a part reads the part's
  parent first and never moves a part of another issue; a bot named bare
  in `TEHAS_ALLOWED_LABELERS` no longer counts as a labeller.
- `console pins` reads the pinned tools' releases anonymously. The
  workflows are now checked with zizmor on every pull request.
- Read-only mode (`TEHAS_READ_ONLY=on`) is not proven in this release and is not to be relied on. A later release proves it.

### Adopter action

A factory that relied on a bot listed bare in `TEHAS_ALLOWED_LABELERS`
to approve makes it the millwright or takes it off the list. If
`tehas update` stops because a bare pair holds another id and that pair
was the bot, run `tehas update --accept-id <slug>[bot]`.

If you run with `TEHAS_READ_ONLY=on`, do not rely on it to keep the host from writing to GitHub in this release.

This is a development step toward 2.0.0 and is not recommended for
anyone to run; stay on a 1.4.x release until 2.0.0.

## v1.4.1 (2026-11-23)

### Changes

- A `state/account-ids` file that cannot be read with certainty now stops `tehas update` and `install.sh` with 78, names the line and what is wrong, and is left as it is; until it is repaired no listed login counts. A file whose lines only end in spaces or carriage returns is checked as it reads and written back plain.
- A label pins file (`state/labels`) that is there but cannot be read, such as a symbolic link, a file tehas may not read or one with a malformed line, no longer counts as no file. The poll refuses every granting `tehas:` label and logs one warning line until a person repairs it, the Protolab publishes no ticket, and `tehas labels` stops with exit 78. None of them writes over the file. See the label pins section of the GitHub App page. Blank lines, Windows line ends and spaces or tabs after an id are not damage: they are read past.
- A checkout follows pi-rukas's 0.15 line (`PI_RUKAS_FOLLOW=release:0.15`), so a 0.16 waits for a tehas change.

### Adopter action

None. Update as usual; no setting, store step or host step changes.

## v1.4.0 (2026-11-22)

### Highlights

- **The last release before the 2.0 refactor.** v2.0.0 is a refactoring release that forks from this tag. Work not built yet (outsource, carry, pipe, and finishing plugins and the wiki) is planned for v2.1.0.
- **pi-rukas v0.14.99.** The release pins pi-rukas v0.14.99, which has the `wiki` verb the product wiki builds with.
- **Plugins and the product wiki, closer to done and still off.** Both are features still being built, and a release refuses to turn either on. New since v1.3.0: the plugins' gate is wired into install, the edge router and setup, a plugins menu lists granted views, and the wiki has its build. A review of the plugins code before this release fixed several security bugs in it, all in code that a release never runs.

### Changes

- `tehas panel set` refuses an id that starts `p-` with 64. Those ids are kept for plugins' views, which `tehas update` docks as `p-<name>` and takes away when a plugin goes or is refused (#2633).
- `tehas setup --new-app` names the callback URL `https://plugins.<domain>/_auth/callback` in the app's manifest when `instance.env` has `TEHAS_DOMAIN`, and keeps the client id and secret GitHub returns in `~/.config/tehas/github-app.client-id` and `github-app.client-secret`, mode 600. `tehas setup --app-client-id <id> --app-secret-file <file>` writes them for an app made before (#2633).
- Plugins, still being built: `install.sh` builds and installs the gate `tehas-plugin-gate` and its unit only while the feature is on, and the edge router sends every `plugin-<name>` and `plugins` name to it first. `TEHAS_PLUGIN_GATE_ADDR` defaults to `TEHAS_HOST_ADDR`'s address on port 8095. Fixed before release: a plugin's build reads its Dockerfile and skills only as regular files, refuses `.gitattributes` and `RUN --mount` of a cache, ssh or secret; `tehas update` restarts a running gate so it reads the access list again; a view is served only for the commit that built it; a hook's findings page shows its verdict, and a hook acts on the plugin's grants and pin as they are when it runs (#2633).
- The product wiki, still being built: `tehas wiki build [--full]` and `tehas-wiki.timer` ask for a build, which pi-rukas's `wiki` verb writes in a container of its own kind with the code and the raw sources read-only, no token and a low CPU weight. The host checks and renders the pages, with any HTML in them shown as text (#2687).

### Adopter action

Run `tehas update`. The store stays at schema 23.

Only for a factory that will run plugins once they ship, with a GitHub App made before this release: add the callback URL `https://plugins.<domain>/_auth/callback` on the app's settings page, generate a client secret, and run `tehas setup --app-client-id <Client ID> --app-secret-file <file>`. In the proxy in front of the host, add `plugin-[a-z][a-z0-9]*` and `plugins` to the edge's names, and in Cloudflare bypass the cache for both.

## v1.3.0 (2026-11-21)

### Highlights

- **The MCP server answers from the product's history.** With `TEHAS_MCP_CHECKOUT` set to a full clone of the product, a full key gets `factory_git_log`, `factory_git_show` and `factory_git_blame`. The clone is mounted read only and read without running `git`. A client's connection asks the new `tehas-mcp-fetch.socket` for a fetch, at most once a minute and only forward, and the git tools say when the clone moved (#2709, #2715).
- **The MCP server gives tickets.** While it is on, the status run reads the repository's issues and pull requests into `~/tehas/mcp/tickets/`, and a full key gets `factory_ticket` (body, comments, labels, epic, sub-issues, merge commit) and `factory_tickets`, a search (#2718).
- **A planning session's end counts at once.** A poll that ends a planning session asks for the next poll at once, so a ready issue no longer waits two timer polls. `tehas limit set` and `tehas limit clear` ask for a poll when they let more cycles run while an issue waits (#2708).

### Changes

- The state store moves to schema 23 at the next `tehas update`, which backs it up first. Schema 22 keeps the GitHub user id of the person who filed a plugin's record; schema 23 lets a plugin's run be a tool call, with the size of its answer. Both serve plugins, which are off in this release.
- Plugins are still being built and off in every release. New since v1.2.0: the runner and its timer, the gate behind a GitHub sign-in, views and the sandboxed frame for kept files, tools and `tehas plugin call`, and the hook after work with its commit status. `tehas plugin check <dir>` works with the feature off: it checks a plugin's folder on any machine, with no settings (#2633).
- The product wiki is registered as a feature still being built, `wiki`. A release refuses `TEHAS_WIKI=on` with 78, and `/wiki` answers 404 while it is off (#2687).
- An alpha or a beta release gate no longer runs the Kani proofs. A release candidate and a release still do, in three shards that run side by side when there are runners for them.
- `scripts/tag-release.sh --version vX.Y.Z` names the release to tag.

### Adopter action

Run `tehas update`. It migrates the store to schema 23 and installs the MCP fetch units.

To use the MCP server's git tools, keep a full clone of the product on the host, set `TEHAS_MCP_CHECKOUT=<path>` in `~/.config/tehas/env`, and restart `tehas-mcp.service`. A shallow clone is refused.

## v1.2.0 (2026-11-21)

### Highlights

- **A store deadlock is gone.** The bundled SQLite moves to 3.54.1 (rusqlite 0.41). SQLite 3.51.1 could deadlock two threads of one process that opened and closed the same database at once, which stopped the model proxy's job channel and hung the contractor tests in `tehas check-product --sandbox` (#2536). It also fixes RUSTSEC-2026-0459.
- **The product check runs as a cycle does.** `tehas check-product --sandbox` gives the product's install and gates the memory and CPU limits a cycle's container gets, in place of a fixed 4 GiB, so a large build no longer has its compiler killed on a host with many CPUs.
- **A typed kit.** The kit's modules carry JSDoc types, checked strict by a pinned tsc 7.0.2, and the kit ships `vendor/solid.d.ts`, so a program that copies the kit gets its types. The release's pins step moves the kit's Solid within 2.x and tsc within its major (#2629, #2632, #2660).
- **The family under one command.** `tehas <part>` runs the other parts of the tehas family, such as `tehas industry`. Each release also carries `tehas-front`, a small signed `tehas` for a machine that runs no factory.
- **Tests of Rust code are in Rust.** The shell tests of the dispatcher, the cycle, work, update and status are Rust tests now, about 25,000 lines of shell fewer, and `scripts/test-lines.max` holds what is left.

### Changes

- `tehas wake` asks the factory for a poll now (#2436). `tehas order --json` adds `starts`: for each ranked issue, whether the last poll started it or the reason it did not. `tehas blockers [--json]` shows the holds between issues and the chains behind them (#2442). These only add: no field or exit status of an existing command changes.
- With `TEHAS_MILLWRIGHT_EPICS=on`, a `tehas:ready` that someone other than tehas took off an epic no longer approves its sub-issues (#2605).
- `bootstrap.sh user` follows the instance's `PI_RUKAS_FOLLOW`, as the sandbox build does, and a release's pinned pi-rukas commit is fetched by its id when no tag or branch holds it any more (#2603, #2604).
- A product can pin its own Node in the sandbox with an instance layer, and pi and tehas's npm tools keep tehas's Node (#2607).
- A factory that acts as a GitHub App now gets previews of its own pull requests (#2621). `TEHAS_EDGE_ONE_LEVEL=on` names the edge's hosts one level under a domain that is itself a subdomain, such as `uat-12-demo.example.org` (#2618).
- A park comment says what a person does on the host where pi-rukas named `/work --restart --allow-protected` (#2637).
- `tehas check-product` stops with 78 when the slice cannot be used, as `tehas work` does.
- The state store moves to schema 21 (`plugin_runs` and `plugin_records`) at the next `tehas update`, which backs it up first.
- Plugins are still being built and off in every release: their settings, manifest, `tehas plugin` and `tehas plugin review`, and the fetch and build in `tehas update` with the feature on.
- A new manual page, Start (`/start`), for a coding agent a developer sends to install tehas. The files in `api/` are CC0-1.0.

### Adopter action

Run `./bootstrap.sh user` from the platform checkout after updating. It installs the pinned tsc and moves the pi-rukas clone to the image's commit. `tehas update` then rebuilds the sandbox image and migrates the store to schema 21.

To keep a product's tests on its own Node, copy `instances/example/product-node.Dockerfile` to the instance's `sandbox.Dockerfile`, set the version and its sum, and run `~/tehas/sandbox/build.sh` and `tehas check-product --sandbox`. A layer that unpacks a Node over `/usr/local` should move it to a prefix of its own.

## v1.1.0 (2026-11-20)

### Highlights

- **Solid 2 front-end kit.** `host/fun/kit/` carries Solid 2 as one vendored module, with no build step. The dashboard at `/dashboard` is now drawn by Solid islands on it and looks the same. `host/docs/frontend.md` describes the kit.
- **Releases pin pi-rukas.** A release's `host/versions.env` pins the pi-rukas commit its release gate built against, so every install of a release gets the same pi-rukas. pi stays pinned at 1.5.2. An install from a checkout still follows the newest pi-rukas release.
- **Node 26.** Node moves from 22.23.5 to 26.13.1 (LTS), on the host and in the sandbox image, where a product's tests run too.
- **Proofs on the release gate.** Kani proves the label grant decision, retries, the slice arithmetic, the zip path rule and placement on every release.

### Changes

- The dashboard's times beside the issues, the queue and the previews show; they were empty before. Every island that reads a `/live/` file shares one poll of it.
- The kit's feeds, streams (server-sent events and NDJSON) and presses cover what a hand-written page client did: headers, credentials, backoff, optimistic posts. See `host/docs/frontend.md`.
- The docs server sends `Cache-Control: no-cache` for files under `/fun/` without a content hash, so a browser no longer keeps an old copy after an update. Hashed files in subfolders are cached for ever, as the others are.
- An install stops, before it installs anything, on a symbolic link in `~/tehas/fun` or `~/tehas/docs`, and names the path. It copies the dashboard's pages last, so a failed install leaves the old pages working.
- `versions.rukas.latest` in `tehas status` and the factory API names the release a pinned pi-rukas commit is; a host installed from a release showed nothing.
- An instance's `PI_RUKAS_FOLLOW` in `instance.env` still wins for the sandbox image. `bootstrap.sh` does not read it (#2603).
- A `TEHAS_CYCLE_RESERVE` too large for the slice no longer overflows the memory the error message names (#2446).

### Adopter action

Run `./bootstrap.sh user` after the update (the update's `later:` line says so). It installs Node 26.

A product's tests now run on Node 26 in the sandbox. A test that depends on Node 22's behaviour or error text may fail, and `tehas setup` then stops at `check-product --sandbox` with exit 3. Fix the test and run `tehas setup` again. Node 26 no longer ships corepack, so a `sandbox.Dockerfile` that runs `corepack enable` must install yarn or pnpm itself.

If anything in `~/tehas/fun` or `~/tehas/docs` is a symbolic link, replace it before you update. Move your own files out of `~/tehas/fun/kit/` and `~/tehas/fun/factory/`: the install now removes what the release does not have there.

A program that builds pages on the kit copies `host/fun/kit/` whole at a tehas tag and checks it against `kit/MANIFEST`. `host/docs/frontend.md` says how.

## v1.0.1 (2026-11-20)

### Changes

- `tehas labels` pins a label that was there with no pin when GitHub says it was created within a minute of a label already pinned, as one `tehas labels` run made them. So the update to 1.0 pins the `tehas:blocked` an older tehas made, and `tehas setup` no longer stops on it. A label renamed to a pinned name keeps its creation time and is still refused (#2581).
- The poll's comment read costs a tenth of what it did. It no longer asks every comment for its edit history: it asks only the comments GitHub says were edited, by their ids, and puts each history back where the comment read gave it before. A chunk of ten issues' comments now costs GitHub 1 point instead of 10. What the rules read is unchanged: an edit by an account the start rules do not take still holds a start, every edit counting. When a history cannot be read, the rules that judge it hold or wait: a start held on an issue's edits stays held, and a box the millwright ticked in a planning question waits for the next poll without acting or writing a note. The finish asks no longer pay for a history read they do not use.

### Held back

- Node 26.13.1 is out, a new major version. `host/versions.env` keeps 22.23.5: the move is a person's call.

### Adopter action

A host that stopped on `not pinned: the label tehas:blocked ... was there before with no pin` updates to this release, and its setup pins the label. If `tehas labels` still names it, the label was not made with the others: check it on GitHub and pin it by hand as the message says.

## v1.0.0 (2026-11-19)

### Changes

- The pinned ctx7 moves from 0.11.1 to 0.12.2.
- The schema of `tehas status --json` and the manual say the fields of `contractors` may change while outsource is still being built.
- The features page says what has been seen on a host and what only the tests cover. Rows of features still being built say so first, and stale claims are gone (#1790).
- The manual names no command that does not exist: `tehasbot clean`, `tehasbot review` and `tehas-cycle finish` where it said `tehas clean`, `tehas review` and `tehas finish`. `tehasbot clean --help` names `console clean ended` in place of a script that is gone (#1790).
- Troubleshooting lists the four lines the poll logs for a `tehas:finish` ask (#1695).
- The features page's Known limits name what a person running tehas should know
  before 1.0 and what to do about each: the token, network and model key a
  cycle's container holds, what the cycle's token may write, GitHub's bad
  minutes, the issue read again after the approval check, the lean driver,
  `live/` files, the MCP server on a private network, a ticked retry under a
  limit of 0, and a kept installation token.
- The operating manual has "Updating from 0.30.x to 1.0": edit the settings,
  drain, update, labels, and every setting, label, command form, field and
  exit status 1.0 renamed or removed, with what to do for each.
- The manual's front end page says the pages read the files under `/live/` add-only, and a committed sample of each file the pages read is now tested against the page code.
- `host/release/install --version` takes a prerelease too, such as `v1.0.0-beta.1`, so a new host can install a beta.
- `api/renames-1.0.tsv` lists the names 1.0 removed that it missed: the label `cross-project`, `tehasbot improve`, the feature words `fixer-grant`, `refresh-conflicts` and `refresh-pr-sweep`, and the fields `fixer` and `refreshScan` of `tehas api --json`.
- `TEHAS_REFRESH_CONFLICTS` and `TEHAS_REFRESH_EVERY` are rows of `api/renames-1.0.tsv`, so `tehas update --check` lists a line that still sets one. A value the timed scan took still loads and is dropped; any other stops every command with 78 and a line that says the scan is removed.
- A line that gives a value to a setting of a feature still being built, a `TEHAS_OUTSOURCE_*` setting or `TEHAS_PROTOLAB_ZIP_HOSTS` in this release, stops every command with 78 and names the feature, as its switch set to `on` does. Nothing read these lines while the feature could not be turned on.
- `api/status.schema.json` says the fields of `prototypes` may change in a minor release, as `running[].progress` does, and the status samples no longer name another program in an order's reason. The manual says the feature word `clean` means the hourly cleaner runs on the host, and no longer says `TEHAS_GITHUB_APP_INSTALLATION` and `TEHAS_BOT_LOGIN` are ignored: both stop every command with 78.
- The public surface is pinned in the repository: `api/commands.txt` lists every `tehas` command, its subcommands and the flags of each, with the flags only a unit or the dashboard writes marked internal; `api/api.schema.json` with samples is the schema of `tehas api --json`, and `api/features.txt` holds the words of its `features`. The gate fails a command, a subcommand, a flag or a feature word that changes without them.
- `tehas start --json`, `tehas state check --json`, `tehas refresh --pr N --json`, `tehas export --json` and `tehas analytics copy --json` each have a schema and samples in `api/`, and the manual names every field. `tehas top --json` is marked not public.
- `console forge`, an internal command the manual offered to bash callers, is gone: nothing called it, and the contract lists `console` subcommands as internal.
- When a lean run ends not ready because the repository's `.pi/work.json` names no `verify.test`, or does not load, the park comment now says the repository needs the setting, links the manual, and says the issue's text is fine. Before, it asked for a better `pi-spec v1` block. The retry boxes are unchanged.
- The park of a lean start that `tehas work` refused now names what was not supported and who is at fault. When the sandbox image's pi-rukas lacks it, the comment says to rebuild the image to keep the issue on lean, or to take `tehas:lean` off to run it on classic, said as a change of driver. When tehas passed `work-lean` a flag it never takes, the comment says this is a fault in tehas and asks for an update, not for the label to come off; a Retry of that park is not held for the label.
- `dispatch.log` has a start's line before the lines of the cycle it starts. Before, a start refused at once could log `done #N` before `start #N`.
- A start refused before its runner ran logs one line that names the refusal, in place of the warnings about a missing result and progress.
- A classic start refused by `tehas work`'s check now ends as `refused`, as a refused lean start does, and not as `unknown`.
- `/health` and `tehas status` say when the last start was refused, with a few words of why, rather than nothing: `The last start was refused before anything ran: #7, the sandbox image lacks what it was given.` The status does not fail on it.
- The shell tests link `lib/` into their scratch trees with one helper that replaces a link already there, so an interrupted or repeated run no longer leaves a stray `lib/lib` in the checkout.
- The manual says `.pi/worktree-setup` is run with POSIX `sh`, not by its first line; that a preview can send same-site requests to a host that fronts the dashboard's domain, and what such a host does about it; and that a kept GitHub token is used for up to 50 minutes after the app loses the repository.
- A plan's title and body, the comment that ends a planning session and the comment on an issue a refine replaced are masked before they reach GitHub, as other planner text already was. A plan's title is cut at 256 characters.
- The crates' build scripts in `install.sh` are no longer given the model keys or any other variable whose name holds KEY, PASSWD or CREDENTIAL, in any case.
- A poll that cannot read the issues labelled `tehas:plan` or `tehas:refine` no longer ends: it logs a warning, starts no planning session and still starts cycles from the ready queue (#1702).
- The Protolab's log says why a pass found nothing: the open tickets could not be read, with gh's reason, or GitHub's answer was not a list. A pass with no GitHub credential says so, and a file GitHub refused to it is listed on the page as asked for without one. The unpacker's line about a zip is masked for tokens before it is logged.
- A Retry ticked in a park comment now counts as waiting work in `demand.waiting`, so a program that holds the limit at 0 while nothing waits raises it and the retry starts (#1776).
- Store schema 18: an outsourced job has two tokens. The model token goes into the container's `models.json` and reaches only the model paths. The job token stays with the contractor program and reaches only the job channel. Each is refused on the other's paths with 403. Both are made together, end together, and survive a restart of the model proxy. Outsource is still being built and cannot be switched on.
- `tehas setup` rebuilds the sandbox image when the instance's `sandbox.Dockerfile` changed. It used to leave an image on the current pi-rukas commit as it was, so the change reached cycles only after `tehas update`.
- The poll's tidy gives `tehas:shipped` to a closed issue that a merged pull request closed when it tidies several issues at once. Its read of what closed them now names each issue by number in the repository; the search it used before matched the issues' text, so it often found none of them and logged that no merged pull request was read as the closer.
- The docs server no longer serves the live console of a running cycle unless the instance sets `TEHAS_SITE_CONSOLE=on`. Without it `/live/console-<n>.txt` and its `.now` file answer 404 and the console panels of the site stay empty. A full key of the MCP server still reads the console.
- An archive attached to an issue is read more strictly: an entry that claims more than the room left is refused before any of it is unpacked, an entry whose place in the archive cannot be worked out is left out as damaged, an unpacked file never replaces one already in the directory, and a retry holds an archive to the files it gave, each to its own bytes, with none added or gone (#2248, #2258).
- Outsource, still being built: the proxy's listener serves a contractor the factory's sandbox image (`/outsource/v1/image`, by the contractor's key), and by a job's token its code index (`index`), a git bundle of the product's tip (`bundle`) and the issue's images and files (`attachments`). The contractor program takes the product, the index and the files from there instead of cloning or fetching them, and loads the factory's image when the factory names another (#2363, #2365, #2380, #2381).
- With outsource on, a cycle's vipune calls go to the factory through the cycle's issue relay, in-house and on a contractor alike, and the factory runs the pinned vipune for the cycle's own database. The image's `vipune` is a stand-in that runs the real one when the factory does not ask for its calls. Outsource is still being built and cannot be switched on (#2366).
- Outsource, still being built: the proxy's listener has an egress tunnel route, `/outsource/v1/egress`, an HTTP/1.1 Upgrade that takes a job's model token and reaches only GitHub, the registries and `TEHAS_EGRESS_HOSTS`, never a model endpoint, a private address or the factory itself. The contractor program's clone and salvage push go through it (#2378).
- Outsource (still being built): a job names the factory's account, and before the container starts the contractor program makes that account the owner of the cycle's folders when the container runs as it: the workspace, the code index cache, the relay folder and the cycle's other writable folders. The code index refuses a cache folder it does not own (#2364).
- A container's `--cpus` is capped at the CPUs the Docker daemon counts. A daemon started before the host was given more CPUs refused every cycle's install with exit 125; tehas now sizes the containers for Docker's count and logs a line naming both numbers.
- A start that a step of `tehas work` stopped before the runner ran is parked with a comment that names the driver and, for a failed product install, what failed, such as `docker refused --cpus 47.00, it counts 16 CPUs`, instead of `status unknown, last step -`.
- The contract freezes the host namespace: `/host/` on the factory's origin belongs to the host that fronts the factory's domain, tehas serves nothing under it, and the host bridge stays `bridge: 1`. New tests hold the docs server's 404 for any path under `/host/`, a ticket note's link rule, and a host menu item opening in the dock.
- The manual's page "The host" at `/host` is served again: the docs server keeps its 404 for the host's namespace to paths under `/host/`.
- The sandbox image hands `/home/vscode/.npm` to the cycle's user, so npm in a cycle no longer fails on a root-owned cache. The image build stops when that user cannot write to npm's cache (#2407).
- The sandbox image sets `ORT_INTRA_OP_NUM_THREADS=1`, so vipune no longer writes onnxruntime affinity errors to stderr on every call under a cycle's cpuset. The build's smoke run now also runs vipune on one CPU of a cpuset and refuses an image whose vipune writes to stderr there (#2408).
- The move of the pinned tools takes a prerelease as the release it writes to, such as `v1.0.0-beta.2`, so the release script moves pins before a beta too.
- The prototype build refuses an issue type event whose actor or stamp is not text, and keeps the published page, instead of reading it as an account that is gone and taking the page down (#2242).
- The pause flag `state/pause.json` is read once, under the 1 MiB bound and not through a link. A flag over the bound, or a link, reads as unreadable and keeps the factory paused (#2251).
- `analytics prune` names an expired kept-aside database it could not delete in a `WARN` line and exits 73, where it used to exit 0 (#2261).
- `TEHAS_POLL_SECS` sets how often the dispatcher timer polls, from 30 to 3600 seconds, 120 by default. `tehas setup` and `tehas update` apply it as a drop-in for `tehas-dispatch.timer` and restart the timer, and remove the drop-in at the default. `tehas status` names an interval off the default on its poll line.
- `tehas dispatch --soon` asks for a poll and returns at once: it writes `state/dispatch.again`, and `tehas-dispatch.path` starts the poll, or starts it after the poll that is running. Another program on the host, such as a webhook receiver, can use it to wake the dispatcher.
- `install.sh` installs outsource's model proxy (`libexec/tehas-proxy`), its unit `tehas-outsource-proxy.service` and the contractor program (`libexec/tehas-contractor`) only while `TEHAS_OUTSOURCE` is on. With it off nothing of the feature is installed. `scripts/pack-release.sh` takes the two programs with `--proxy` and `--contractor`. Outsource is still being built, so a release does neither (#2278).
- The manual's outsource page says how to switch the feature on, lists all its settings, says where a cycle runs, and has a Known limits section: trusted hosts only (#2278).
- The pinned gh moves from 2.104.0 to 2.105.0.
- The pinned Playwright moves from 1.65.0 to 1.65.1.
- `TEHAS_DISK_WAIT` is read by one rule: one or two digits with no leading zero, 10 seconds for anything else. `console disk` and the dispatcher's disk read no longer take `+5` or `05` as a wait (#2197).
- When the dispatcher checks whether a comment it may have posted is on the issue, it now takes one `[bot]` off a login, as the poll does, so a comment by `slug[bot][bot]` no longer counts as the bot's (#2200).
- A park owed a retry after a provider outage whose record the dispatcher cannot read is now logged. One with no start time is spent once instead of being skipped in silence every poll (#2204).
- A directory a product's test left closed in a cycle's scratch (mode `000`, owned by the factory's account) no longer stops every later start of the issue: the start opens it up and empties the scratch. When the scratch still cannot be made, the park names the folder instead of only "exit 78" (#2455).
- `api/settings-rules.json` marks each row of a feature still being built with `"building": true`, and `api/api.schema.json` no longer requires a building feature's key in `flags`. Such rows and keys are not contract and may change until the release that ships the feature. The contract page gains the rules for 1.x: readers ignore fields they do not know, a 1.x release only adds fields, enum values and exit statuses, and the update to 1.0 comes from 0.30.x, 0.31.x or 0.32.x.
- The features page lists the poll's hold while the sandbox cannot push and the settling of a GitHub write that may have reached GitHub, both covered by the tests and not yet seen on a host. It drops the ticked retry limit fixed in #1776, the bot account's token and the separate Spec pin row, and names two limits: a park the host caused holds its issue until the body changes or Retry is ticked (#1742), and nothing deletes the branches of closed issues (#1791).
- `api/surface-1.0.txt` lists the public surface of 1.x: every public command, subcommand and flag, setting, role, label and `--json` field. The gate fails when one goes away. `host/docs/contract.md` names it.
- `tehas update` and `tehas update --check` on a 1.0 host list every setting tehas 1.0 renamed or removed that the instance still sets, as the manual says, instead of only the first.
- 1.0 updates a host on 0.30.x, 0.31.x or 0.32.x. A 0.30.x host can name only a release candidate or the release with `tehas update --to`, not an alpha or a beta; update to v0.32.0 first to try a beta. The store's tests now migrate the stores v0.31.0 and v0.32.0 made, and a shell test updates a home a v0.32.0 install left.
- The update manual names a known limit: a program that manages the factory and writes 0.30 names such as `TEHAS_TICKET_CONCURRENCY` into its `instance.env` stops the update with 78 until the manager writes 1.0's names.
- `tehas dev` no longer refuses to start, with exit 78 and "is not a directory of this account", when the cleaner takes the clone's build output just as the command makes it. The directory is made again once the command holds the clone's lock (#2477).
- `spec-pipe`, still being built: the manual defines the pull request spec block, version 1, and tehas can read it. The manifest's `spec` entry names the block version a cycle writes in `block`, and a runner that lists `issueSpec` is expected to write it. Nothing writes or checks the block yet (#2480).
- `spec-pipe`, still being built: with the feature on, a handoff whose approval pins a spec waits for a merge only when its pull request's spec block names that sha256. A pull request with no block, a block of another sha256 or one tehas cannot read parks the issue with `needs-human-attention` and the park reason `spec-block`, and stays open (#2481).
- The release tarball now carries `tehas-proxy` and `tehas-contractor`, the two programs of outsource. A host installed from a release still installs them only while `TEHAS_OUTSOURCE` is on (#2463).
- `console slice room` names a reserve that is no size as what it is:
  `TEHAS_CYCLE_RESERVE=<word> is not a size` instead of "the slice was not
  probed", so the line points at the setting and not at
  `/sys/fs/cgroup/tehas.slice`. Its reserve field prints the setting's own
  word where a size is printed in bytes, and `nosize` when the name is unset,
  so the line keeps its places. A pressure figure too big to count counts as
  the slice stalling, not as a slice that never stalled (#2235).
- `install.sh --lab-build` installs a build from a checkout that reads `TEHAS_TEST_FEATURES`, so a lab host can prove a feature that is still being built. A release tree is refused with 78. While the variable is set, health warns, `tehas status` prints a `features` line and `tehas status --json` has `testFeatures`; a release that finds it set says it does not read it. See "Proving a building feature on a lab host" in the manual (#2489).
- The header of the docs and the business page shows a new wordmark, teHas in IBM Plex Sans Bold with the upper right of the H cut at the crossbar.
- Part of the lean driver, still being built: a release refuses
  `TEHAS_DRIVER=lean`, so nothing changes on a host yet. With lean on and
  `TEHAS_DRIVER=lean`, a start with no driver label runs lean when the issue's
  text holds a `pi-spec v1` block and classic when it does not, and the poll
  logs which and why. `tehas:lean` and `tehas:classic` from an account in
  `TEHAS_ALLOWED_LABELERS` then each choose the driver for one issue (#1099).
- `install.sh --lab-build` builds with the marker `TEHAS_LAB_BUILD=on` in place of debug assertions, so a lab build reads `TEHAS_TEST_FEATURES` and none of the tests' other hooks (#2500).
- Health warns on a lab build even with `TEHAS_TEST_FEATURES` unset, and `checks.testFeatures` on `/health` and `testFeatures` of `tehas status --json` carry a new field `lab` (#2501).
- `build.sh --if-moved`, which `tehas setup`, `tehas update` and `bootstrap.sh user` run, now rebuilds the sandbox image when the instance's `sandbox.Dockerfile`, or a file it copies, changed since the image was built. The instance's layer carries the sum as the label `tehas.layer` (#2496).
- `install.sh` builds the programs without the caller's rustflags or release profile settings (`RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS`, `CARGO_BUILD_RUSTFLAGS`, `CARGO_TARGET_<triple>_RUSTFLAGS`, `CARGO_PROFILE_RELEASE_*`) and without the rustflags of cargo's configuration files, so `-C debug-assertions` there can no longer turn on the store's test hooks. The release workflow builds the same way (#2512).
- The pinned bun moves from 1.4.4 to 1.4.5.
- Health now compares the sandbox image's instance layer too, as `build.sh --check` does. `checks.rukas` gains `layer` (the image's `tehas.layer` label), `instanceLayer` (the sum of the instance's `sandbox.Dockerfile` and what it copies) and `layerMoved`, and `/health` says `warn` while the layer moved. The MCP server's `factory_status` passes the three fields on (#2520).
- The front pages, the manual, `llms.txt` and both share images name tehas "The Lean Software Factory". A new manual page, `/lean-software-factory`, says what makes it lean and links the Pi software factory page, which stays.
- The sandbox build's vipune check no longer refuses a good image when dockerd turns down the CPU it picked. In a container whose cpuset moved after dockerd started (Incus with `limits.cpu`), `tehas update` to a 1.0 beta failed with "Requested CPUs are not available". The check now runs again on a CPU both the build and dockerd name (#2519).
- `tehas status --json` has `previews` on a host that runs previews: each open pull request with a preview, by `number`, with the preview's `state` and, while it serves, its `url`. `tehas api` names the feature `status-previews`.
- A host bridge menu item can ask to open as a page of its own: with `"open": "page"` the front pages draw it as a plain link that opens its page in a new tab, with no dock or frame. An item without the field, or with any other value, opens in the dock as before.
- The review loop is now a feature still being built, as no run of it was
  seen on a host. A release refuses `TEHAS_REVIEW=on`, and a
  `TEHAS_REVIEW_REPO` line, with exit 78 and names `review`. `tehas api
  --json` lists `review` in `flags` as `false`, `install.sh` no longer
  installs `tehas-review.service` or `tehas-review.timer`, and `tehasbot
  review` exits 0 at once. `TEHAS_REVIEW` and `TEHAS_REVIEW_REPO` stay on the
  frozen surface with their meaning. `tehas update --check` lists every line
  of a building feature an instance sets, not only the first. While review is
  off, an update stops and disables `tehas-review.timer` where an earlier
  release left it enabled, and keeps its unit files (#2488).
- A plan written onto its issue whose edit timed out or got a 5xx is no longer taken as written when the plan kept the issue's title, or when the issue's text starts `Replaces #`. The next poll writes it again unless the issue already holds the plan's text. A cycle's note in the body of an issue that a refine filed is no longer taken as written when the edit did not land (#2542).
- A start from `tehas start N` that gives up before its cycle runs, on a GitHub error or a busy store, keeps the host's approval, so the next poll tries again. Before, the approval was deleted and the issue never started. When the cycle's unit does not come up, the comment now says to run `tehas start N` again, not to apply `tehas:ready` (#2543).
- When GitHub times out or answers 5xx on the `tehas:running` mark of a start, the poll reads the issue once. A mark that was made starts the cycle. Before, the start was undone and the next poll parked the issue with `needs-human-attention` (#2544).
- When GitHub fails the read of the control issue's labels, `tehasbot status` takes `tehas:pause` from the issue's events, and when that read fails too it keeps the pause switches of the snapshot before and names `pause` in `stale`. A paused factory is no longer shown as taking work, or as paused by a lift nobody made (#2545).
- MCP `factory_status` leaves out `hold` and `held` when the poll's report is more than ten minutes older than the health file, as a paused poll does not rewrite it (#2546).
- A poll that cannot list `~/tehas/state/cycles` now ends with exit 1 before it acts. It used to read that as no cycle running: it removed the containers of live cycles, parked their issues and could start past the limit (#2547).
- A cycle killed before it reported (a power loss, the OOM killer) no longer reads as running. `tehas status` says `killed before it reported: tehas stop N ends its record` for such a host start, and `tehas state pack` and `load` refuse with that reason in place of `a cycle is running for #N`. The store's `approval-hosts` gives each cycle its lock's state (#2548).
- When `install.sh` stops before it installs anything after a release update switched `~/tehas/current`, `tehas update` points current and the sandbox uid tag back where they were, so a plain `tehas update` reinstalls the version the host ran (#2551).
- A host that runs from its platform checkout at a tag newer than the newest release, such as a prerelease, moves to the release of that tag with `tehas update` instead of back to the newest. An unpublished tag changes nothing (#2552).
- `sandbox/build.sh` now says that the uid tag names the platform image without the instance layer when the layer of `sandbox.Dockerfile` fails to build or fails its smoke run, instead of saying the tag was left as it was (#2553).
- Going back to a release whose sandbox image is still tagged no longer puts that image back when it was built from another `sandbox.Dockerfile` than the instance has now; the sandbox build the update owes runs as on any other update (#2554).
- A classic retry of a parked issue now takes `needs-human-attention` off on the host before its runner starts, so a pull request that waits only for a merge gets `tehas:awaiting-merge` instead of being parked again (#2556).
- A start that `tehas work` refused with exit 4 is no longer parked as an image or file that could not be given. The park lists the possible causes and points to the comment that names the real one, and `tehas status` says the same (#2557).
- Building the sandbox image survives a flaky apt mirror: each apt step retries its fetches, and when it still fails it runs once more after 30 seconds. CI, the release gate and the release workflow retry a tool download whose transfer fails, and still check it against its pinned sum.
- 1.0 is the core factory. outsource, spec-pipe, protolab-zip-url, prototype-file, lean and review are planned for 1.1 and stay off in 1.0. The contract lists the settings, commands, fields and labels each adds in 1.1, under the same names.
- A settings load refused for a setting tehas 1.0 renamed or removed, or for a line of a feature still being built, now lists every such line of `instance.env` and `~/.config/tehas/env` at once. An update from 0.30.x shows them all in one run instead of one per run.
- `TEHAS_OVERLAP_HOLD` is a row of `api/renames-1.0.tsv`. `TEHAS_OVERLAP_HOLD=0`, the old default, now loads and is dropped, as a blank value is; any other value still stops every command with 78.
- A malformed `TEHAS_ENERGY` or `TEHAS_MCP` in `instance.env` now names `instance.env` in its message, not `~/.config/tehas/env`.
- The poll reads the disk floor as the settings load does. A `TEHAS_CYCLE_MIN_FREE` such as `05g` no longer switches the floor off; a value it cannot read stops the poll with 78.
- The manual says that the ceilings of `TEHAS_WORK_TIMEOUT` (25200) and `TEHAS_PLAN_TIMEOUT` (7200) are checked by the load only, not by `console settings valid`, and no longer names a `low-gate` rule.
- `tehas start`, `limit`, `order`, `panel`, `host-message`, `freeze`, `thaw`, `pause` and `drain` stop with 78 before they write anything or call GitHub when `TEHAS_REPO`, `TEHAS_CONTROL_ISSUE` or `TEHAS_ALLOWED_LABELERS` is missing or malformed, as their exit tables say.
- A command whose reader goes away exits 141 in every case now: `tehas top --once`, `tehas top --json`, `tehas check-product`, `tehas init-product` and the help texts did not.
- `tehas refresh` exits 78 when `tehas-dispatch` is not installed or cannot run, where it exited 127 or 126.
- `tehas order` exits 78 when the state store is not installed or cannot be used, as `tehas history` does, where it exited 1. Its exit table names the store, not a file.
- `api/order.schema.json` lists `unreadable` among the states of `tehas order --json`, with a sample.
- `tehas order set --json` and `tehas order clear --json` are in the help text and on the public surface.
- `tehas mcp key` and `tehas mcp serve` refuse any other word with 64. `tehas mcp key --bogus-flag` printed a key.
- The MCP tool `factory_disk` now serves the lines of `docker system df` under `full.docker.lines`, masked, as its schema and the manual said.
- `api/disk-cycles.schema.json` now fits what `tehas disk --cycles --full --json` prints: `cut` is left out for a place measured whole, and a container with no command has no `command`, as in `api/disk.schema.json`. `api/disk-cycles.full.json` is a new sample.
- Every MCP tool that takes an `issue` takes 1 to 999999999 and says so in its input schema; a larger number is refused with one message.
- The manual says how to read on after a `factory_search` answer with `next`: `factory_log` from `next.offset`.
- The contract lists `runs.contractor_id` of analytics.db as frozen, says the keys of `rows` in `tehas state check --json` are internal, and says `testFeatures` in `tehas status --json` stays through 1.x.
- `install.sh` writes the store's backup copies, and removes them again, before it copies the first file. A `state/backup` that is a link out of the home, or a disk with no room for the copies, now stops the install with "nothing was installed", and `tehas update` puts `current` back, instead of leaving a new store that refuses the old database.
- `tehas update` writes `state/release-history` before it moves `current`, so a history it cannot write leaves `current` where it was and the message saying so is true.
- A cycle that waits on its issue's lock while `tehas stop` removes the lock file now takes the lock on the new file, where the dispatcher and the cleaner look.
- The state store checks the whole database once a poll (`poll-begin`) and in `upkeep`, `prune`, `migrate` and `check`, not on every heartbeat and record. On an old factory this saves a full read of the database every 10 seconds per running cycle.
- `store upkeep` also cuts `logs/preview.log`, `logs/protolab.log` and `logs/clean.log` past 64 MiB, as it does the dispatcher's log.
- `install.sh` no longer keeps `libexec/github-token` while a cycle runs; no cycle from before v0.30 can still run.
- The dispatcher judges every edit of an issue's body after the approval, not only the last. An edit by an account outside `TEHAS_ALLOWED_LABELERS` now holds the issue even when an allowed account saved the body after it, and so does an edit history longer than the 100 edits the poll reads. The poll reads that history only for edited issues it may start. This is a security fix.
- A GitHub write whose connection broke after it was made (a reset, an EOF, a GOAWAY, a closed connection) is read back before it is sent again, as a timeout or a 5xx already was. Before, a comment could be posted twice.
- `tehasbot status` reads the list of every issue for the breakroom's words at most once an hour, and keeps the words between reads. Each status run was about ten GitHub requests heavier before.
- Security fix: when `TEHAS_ALLOWED_LABELERS` names a GitHub account called `unknown`, a label application the pins refuse, an edit and a title change by no account no longer count as that account's. They still show as `unknown` in the log. The account's own labels count as before (#2449).
- Security fix: when the millwright's app is called `unknown`, a `tehas:ready` or `tehas:plan` the pins refuse, or one by no account, no longer counts as the millwright's. It is taken off as any unallowed label is. The millwright's own labels count as before (#2449).
- Security fix: a label taken off after it was applied no longer approves anything, even when the poll's list of the issue's labels still has it. The poll logs `skip #<n>: tehas:ready was taken off by '<who>' since it was applied` and changes nothing on the issue. The same holds for `tehas:finish`, the driver labels and `tehas:prototype` (#2449).
- Security fix: when `TEHAS_ALLOWED_LABELERS` names a GitHub account called `unknown`, an edit in an issue's edit history that names no account holds the start after an approval, as the last edit does (#2449).
- On a read-only instance (`TEHAS_READ_ONLY=on`), the GitHub token a cycle's
  container, a planning turn or a manual session is given reads only: Contents,
  Pull requests and Issues read. Before, it could write, and only the image's
  `gh` and the container's git configuration kept a cycle from writing. A token
  kept from before the instance turned read-only is made again. `tehas update`
  asks a read-only instance's cycle token for no push and says
  `Cycle token:  OK (read-only: ...)`.
- A release's page on GitHub no longer holds every change since the last release. A release `vX.Y.Z` is published with its own section of `CHANGELOG.md`, and the release workflow publishes nothing when it has none, where it used to take the whole of `Unreleased`. A prerelease without a section of its own is published with what is new since the tag before it, under a first line `New since <tag>.`. `scripts/release-notes.sh` runs `xtask release-notes`.
- `scripts/tag-release.sh` names a release's section itself: for a release whose head has no `## vX.Y.Z` section, its changelog pull request (`changelog-<tag>`) renames `## Unreleased` to `## vX.Y.Z (YYYY-MM-DD)` with a new empty `## Unreleased` above it, with or without changelog fragments. A prerelease whose tag before has no `Unreleased` section is not tagged.
- `CHANGELOG.md` has the sections of v0.31.0 and v0.32.0, which were under `Unreleased`, and `Unreleased` holds only the changes since v0.32.0.
- `tehas check-product --sandbox`, which `tehas setup` runs, stops the product's gates after `TEHAS_VERIFY_TIMEOUT` seconds (1800 by default): the container is killed and the check fails with `the gates did not end within <n>s`, so a gate that hangs no longer holds `tehas setup` or an upgrade forever (#2536).
- The contractor's own tests end a run of the program that takes more than a minute and fail, instead of waiting on it forever (#2536).
- Security fix: when the millwright's start, finish or refresh rests on an approval of `tehas start`, an edit or a title change made in the same second by a GitHub account called `host` now holds it, as a change by any outside account does (#2571).
- A ticked Retry on a question no longer waits with `skip #<n>: its text was changed by 'unknown' after <who> ticked retry` when only allowed accounts edited the issue after the tick. The poll now reads the edit history of the edited issues with a question too.
- A text file unpacked from a zip the issue links is held to 1 MB, as a linked one is, and is left out with "Over the 1 MB limit of a file." when it is larger.
- An image unpacked from a zip is left out with "Over the 10 MB limit of an issue." when it is larger than what is left of the issue's 10 MB of images.
- Security fix: `tehas:blocked` is now a pinned label, like `tehas:ready`. A lone `tehas:blocked` starts an issue once its blockers close, so another label renamed to `tehas:blocked` no longer brings its old applications with it as approvals. `tehas labels` pins it. A `tehas:blocked` the pins refuse starts nothing but still holds the issue it is on.
- `tehas history`, `tehas export` and `tehas state pack` exit 141 with nothing on standard error when their reader goes away, as every other command does. They exited 1, which `tehas history` documents as a busy state store.
- The exit tables of `tehas limit`, `tehas pause` and `tehas drain`, and their help texts, list status 1 for a limit or pause flag that cannot be written. The tables of `tehas refresh` and `tehas dispatch --soon` name the request or file that could not be written.
- `tehas limit set` refuses `--json` with status 64. It took the flag, which was never documented, only when another word followed it. Read the limit back with `tehas limit --json`.
- Security fix: every container tehas starts from the sandbox image now has `--pull=never`. When the local image is gone, for example after `docker system prune -a`, the start stops with `No such image` instead of pulling an image of that name from Docker Hub and giving it the cycle's token and model keys. Build the image again with `~/tehas/sandbox/build.sh`.
- A push check that Docker could not start (exit 125, 126 or 127, or a line of Docker's own) no longer records a push fault or tells the issue the sandbox cannot push. The start stops with 78 and says why, as the poll's probe already did.
- With `TEHAS_EGRESS=on`, each Docker call that sets up the egress proxy ends within 60 seconds, and a start waits at most 15 minutes for `state/egress.lock`. A dockerd that stops answering no longer holds a start and its issue's lock for good.
- The token renewer of a `tehas work` that was killed outright ends within a second, so it no longer keeps the issue's lock and a later `tehas work` of that issue can start.
- The installer and `tehas update` on an aarch64 or arm64 machine now stop at once with "this machine has no tehas release", instead of failing to download a tarball that was never built. Releases are built for x86_64 only, and the manual now says so.
- `tehas state copy` and `tehas state load` examples and samples show the schemas 1.0 prints, and the manual lists the refusal of a copy older than v0.30.0.
- The manual says that a freeze moves only tehas's own time limit: the runner's deadline and the cycle unit's 8-hour stop still count while a cycle is frozen.
- llms.txt and the analytics pages no longer describe the Pi RPC path, which is gone.
- `install.sh` stops with exit 78 before it copies anything when the instance's `sandbox.Dockerfile` cannot be read. It used to copy the new programs first and then say nothing was installed, so `tehas update` put the old version back over half-installed programs.
- `install.sh` refuses an argument it does not take with exit 64 and a usage line. A mistyped `--check`, such as `--chek` or `--tests --check`, used to run a real install.
- The manual says what the store's dry run before the first copy does: it takes the write lock for a moment and needs room in `state/backup` for up to two copies of the database.
- A changelog fragment whose Adopter action is only "None." no longer adds a stray "None." after a release's real Adopter action steps. It still gives "None." to a section that has no Adopter action.
- On a host that runs a prerelease newer than the newest release, such as `v1.0.0-rc.2` while the newest release is `v0.32.0`, `tehas update --check` no longer names the older release as the newest or says `tehas update --to` moves the host back. It says the host is on a prerelease ahead of the newest release, and names the newest prerelease of the same version, such as `v1.0.0-rc.3`, when there is a newer one for `tehas update --to` to move to.

### Adopter action

Before updating from 0.30.x to 1.0, edit the renamed and removed settings in
`instance.env` and `~/.config/tehas/env`, then run `tehas drain --wait 3600`
until no cycle runs. Then run `tehas update`, `tehas labels` and
`tehas limit clear`. While a setting is left to fix, `tehas update` stops with
78, names it and switches nothing. The manual's section "Updating from 0.30.x
to 1.0" in `operating.md` lists every name and what to do for each.

A program that reads `api/renames-1.0.tsv` picks up the new rows. Take `cross-project` off open issues. Take any `TEHAS_OUTSOURCE_*` or `TEHAS_PROTOLAB_ZIP_HOSTS` line out of `instance.env`.

An instance whose public site should keep showing the live console sets `TEHAS_SITE_CONSOLE=on` in `instance.env`, then runs the docs server's `docker compose ... up -d` line again.

If a command logs `its Docker daemon counts <n>`, restart the Docker daemon when no cycle runs (`sudo systemctl restart docker`) so containers get the host's CPUs.

Rebuild the sandbox image (`install.sh` rebuilds it) for the fixes to reach cycles.

On a host with a `sandbox.Dockerfile`, the first `tehas update` or `tehas setup` after updating rebuilds the image once, because the image there has no `tehas.layer` label yet.

On a host with a `sandbox.Dockerfile` whose image was built before the `tehas.layer` label, health says `warn` until `tehas update` rebuilds the image.

A host that set `TEHAS_REVIEW=on` (or `1`) or `TEHAS_REVIEW_REPO` in
`instance.env` takes those lines out before it updates. Otherwise the update
stops with exit 78 and names them. Nothing to do for an enabled
`tehas-review.timer`: the update disables it.

A host that already has `~/tehas/state/labels` has no pin for `tehas:blocked`. Until it has one, a lone `tehas:blocked` starts nothing, and the poll logs `refused: the label tehas:blocked (<id>) has no pin`. Run `tehas labels`: it names the label's id and exits 1. Check on GitHub that the label called `tehas:blocked` is the one tehas made, then add the line `tehas:blocked<tab><id>` to `~/tehas/state/labels` as the command says. A host with no such file pins it on its own.

## v0.32.0 (2026-11-17)

### Changes

- A cycle's workspace holds only recent history: the default branch alone and
  `TEHAS_CLONE_DEPTH` commits of it, 100 by default, where it held every branch
  of the product checkout with its full history. The clone stays local, so
  GitHub traffic does not change; the host no longer packs and copies the
  product's whole history for every cycle. Planning turns, reviews, the code
  index and `tehas check-product` clone the same way; a later planning turn
  and a review deepen theirs to the commit they start from. A refresh deepens its
  workspace until it holds the commit the pull request's branch started from,
  so pi-rukas's ancestry checks answer as in a full clone, and stops with 78
  and the reason when it cannot. `tehas finish` takes a shallow workspace. A
  value that is not a whole number of 0 or more stops every command with 78
  (#2359).
- The manual says a repository with no `.pi/work.json` has no `verify.test` for lean, so a spec with a `test` criterion ends not ready, and the features page records the first lean cycle seen on a factory: the not-ready path, end to end.
- The poll ends a sandbox push fault on its own. Once
  `state/push-fault.json` is ten minutes old, the poll runs the dry-run push
  a start runs, with the App's cycle token and no cycle spent on it, in a
  fresh copy of the checkout as a start's workspace is. It asks only while
  the poll could start a cycle. A pass
  takes the file off and the queue starts; a refusal writes the fault fresh
  and holds starts for another ten minutes. When the poll cannot ask at all,
  it records nothing and the next start's own check decides, as before
  (#2130).
- While the fault stands, `tehas status` prints
  `push      the sandbox cannot push: <git's line> (<login>)`,
  `tehasbot health` fails with it, and `tehas status --json` carries an
  optional `pushFault` object (#2130).
- `tehas update` and `install.sh --check` prove that the GitHub App's cycle token can push, with a dry-run push from the product checkout. When it cannot, they print `Cycle token:  CANNOT PUSH` with the app's login, git's message and what the app needs, and exit 1; a drained factory stays drained (#1740).
- A new optional feature, `spec-pipe` (`TEHAS_SPEC_PIPE`), is registered and still being built: a release refuses it set to `on` with exit 78, and `tehas api --json` lists it in `flags` as `false`. With it on, an issue names its spec with one line of its body, `Spec: <link> sha256:<64 hex digits>`, the link a file attached on GitHub; a line tehas cannot read starts nothing and the poll says why once.
- With the `spec-pipe` feature on (still being built, so a release refuses it), a start of an issue with a `Spec:` line fetches the file and holds its bytes to the sha256 the line names, and the start's approval keeps the link and that sha256. Bytes of another sha256 or a link GitHub refuses with a 4xx start nothing: the label comes off, or the host's approval, outage retry or refresh request that asked is used up, and the issue says why once. A 5xx or a network failure changes nothing and the next poll tries again.
- With the spec pipe on (still being built, so a release refuses it), a cycle is given the spec its approval pinned, fetched again and held to that sha256, and the approved title and body as `approved.json`, both named in the manifest of the issue's directory under `spec` and `approvedText`. A cycle with a spec starts only on a sandbox image whose pi-rukas lists `issueSpec`.
- The manual has a front-end page, `/frontend`: what the dashboard and the front pages may use, how their parts are named, the island contract, the styling rules, the kit and the byte budgets.
- A workspace test holds each page and island under its line in `host/fun/pages.max`, set at today's sizes. A page that grows fails the gate until its line is raised in the same change. Nothing on screen changes.
- `tehas update` reads releases from the repository built into tehas, or the
  one `TEHAS_RELEASE_REPO` in `instance.env` names, and checks their signature
  with the key built into tehas. It no longer reads the repository from
  `~/tehas/versions.env` or the key from `~/tehas/release/minisign.pub`, both
  of which a release writes. An instance that names another repository with
  `TEHAS_RELEASE_REPO` still checks with the built-in key.
- `tehas update` asks the console whether it can run the update by its exit
  status as well as its answer, so a console that answers and fails is not
  asked to update.
- A shell test runs the update on a home a v0.30.x install left
  (`test/update_from_030_test.sh`). [Update](/tools-update) says
  how a v0.30.x host moves to 1.0.
- A new manual page, the contract, says what is public and stays compatible through 1.x and what is internal: the settings and the knob rule, the cycle inputs, analytics.db at schema 4, the pull request spec block, what a feature still being built leaves visible, and one table of exit statuses per public command.
- Every public command gives an exit status one meaning: 1 is a failure, 3 is "the command worked and the answer is no or not yet", 78 is settings only.
- `tehas status` exits 3, not 1, on `fail`, a stale health file or no health file yet.
- `tehas drain` exits 3, not 1, when cycles still run at the end of the wait.
- `tehas update --check` exits 3, not 1, when there is something to update. It still exits 1 when it finds something an update does not fix, or when the sandbox build's own check fails. `sandbox/build.sh --check` exits 3, not 1, when the pi-rukas commit moved.
- `tehas start` exits 3, not 1, when GitHub has no open issue of that number. GitHub not answering is still 1.
- `tehas check-product` exits 3, not 78, when a check fails.
- `tehas setup` exits 1 when a step fails, and 78 only when the step stopped on its settings. It no longer passes on a step's other statuses.
- `tehas analytics` exits 78, not 69, when analytics is off, and 1, not 69, 70 or 73, when the program is not installed, the database cannot be read or the file cannot be made.
- The forge page describes an internal trait: tehas 1.0 promises no forge interface.
- `api/renames-1.0.tsv` lists each changed exit status as a row of kind `value`.
- The MCP tool `factory_log` reads a running cycle's logs: give `issue` instead of `id`, or the running cycle's id, `work-<issue>-<startedAt>`, which names it only while it runs. Before, a cycle's logs could be read only after it ended.
- The MCP tools `factory_sessions`, `factory_session` and `factory_failures` check each answer against the schema they publish. `factory_sessions` leaves out a session whose snapshot line has a field of another type or a word outside its list, and counts it in `leftOut`, for that page; `factory_session` answers such a session with an error that names the field. Their schemas list the words of `outcome`, `kind` and `how`.
- `factory_failures` counts in `outcomes` only the seven outcome words. A run with any other word, like a run with none, counts in `outcomesUnknown`.
- `factory_park` gives `latestOutcome` when a later work run of the issue ended without a park, such as `stopped` for a run interrupted or whose issue closed under it, so the park it answers is not taken for the issue's last word.
- `factory_outcomes` marks a week entry with no readable week `unwindowed: true` when `since` or `until` is given: it is kept, as no window can bound it (#2244).
- `tehas top --json` is named as not a public object: it is the dashboard's snapshot and may change in any release (#2241).
- The dispatcher's poll reads `TEHAS_PLAN_TIMEOUT` and `TEHAS_PLAN_MAX_TURNS`
  by the rules the settings load uses. A value it cannot read stops the poll
  with exit 78 before the lock and before any call, instead of becoming the
  default (#2233).
- A limit file whose `cycles` is not plain digits, such as `1.0` or `01`,
  reads as `unreadable` everywhere. Before, the status said `ok` while the
  dispatcher read it as 0 cycles and started nothing.
- `TEHAS_EGRESS_HOSTS` has one rule for the settings check and the proxy's
  list. A word the check refuses, such as `a_b.example.com` or `x.org:0443`,
  can no longer reach the proxy by another reading.
- `PI_ENSEMBLE_HOST_ALIASES` is a ruled setting: each comma-separated entry
  must be `name:address` or `name=address`, the address an IPv4 or IPv6
  address (bare or in brackets) or `host-gateway`. Any other value stops the
  load with exit 78, and no container is started with it.
- `tehas disk` and `tehas setup` refuse a value they read from a settings file
  that a shell would expand (a `$` or a backtick outside single quotes), with a
  line that names the key and not its value. Before, they took it as written
  while the shell that sources the same file expanded it. For `tehas setup`
  this covers the model key and the instance values it reuses.
- `TEHAS_WORK_REPO` is a ruled setting: an absolute path, else the load stops
  with exit 78.
- The host's own settings have rules too, listed under `host` in
  `api/settings-rules.json` and in a Host settings table of the manual:
  `TEHAS_HOME`, `TEHAS_INSTANCE_DIR`, `TEHAS_MODEL_KEY_<NAME>`, `TEHAS_MCP`,
  `TEHAS_MCP_KEYS`, `TEHAS_MCP_DASHBOARD_KEYS`, `TEHAS_ENERGY`,
  `TEHAS_ENERGY_URL` and `TEHAS_UPDATE_LOCK_WAIT`. A value its rule refuses
  stops every command with exit 78, with a line that never shows the value.
  `TEHAS_UPDATE_LOCK_WAIT` outside 0 to 300 now stops `tehas update` and
  `install.sh` with 78 instead of becoming 10.
- Every other `TEHAS_*` name tehas reads is internal and listed with why, and
  a test holds new names to a rule or to that list.
- A cycle input that the image's pi-rukas does not list no longer stops the cycle, or a weekly review, when a polyfill the image carries declares it. The polyfill is named in the image label `tehas.rukas.polyfills` and lists its inputs in the label `tehas.rukas.polyfill.<name>.inputs`. A name the runner lists in any scope is never opened this way.
- Outsource, still being built and refused in a release, gains its commands
  and its contractor. `tehas outsource invite|list|status|revoke|drain`
  manage the contractors of a factory. The model proxy's listener also
  answers the job channel: a contractor joins with a one-time code, takes the
  job in its hand, checks in, renews the cycle's token, relays its issue
  writes, which the factory checks as the local relay does and makes with its
  own token, and posts the result. `tehas-contractor join|run|drain|doctor`
  runs a job with the same `tehas work` and container as the factory, and
  stops its cycle in an orderly way when it loses the factory: the stop
  signal, the grace, a push of the branch while the job is current, a report,
  and a wipe of the job's files. A cycle on a contractor gets exactly the
  mounts and variables of a cycle at home. With outsource off nothing changes
  (#2274).
- A new setting, `TEHAS_OUTSOURCE_CONTRACTORS`, lists the contractors the job
  channel answers. Empty, the default, refuses every contractor (#2274).
- Outsource, still being built, gains placement in the dispatcher. With the
  feature on, a start from the ready queue goes to a contractor only when its
  repository is in `TEHAS_OUTSOURCE_REPOS`, the issue has lost fewer than
  `TEHAS_OUTSOURCE_RETRIES` jobs, and a contractor fits: heard from within
  `TEHAS_OUTSOURCE_TIMEOUT`, not revoked, draining, resting or busy, with this
  host's image and the room a cycle needs. The one with the most room wins.
  Anything else, or a read that fails, runs the cycle in-house. The start's
  line in `dispatch.log` says where it runs. A release still refuses
  `TEHAS_OUTSOURCE=on`, so nothing changes on a factory (#2275).
- With outsource on, the factory stamps who built each cycle: the start comment, the report's comments and the pull request's body end with `Built by contractor: <name> (job <id>)` or `Built by: in-house`, and each commit a contractor's cycle adds to its pull request carries a `Built-by:` trailer, which the factory rewrites when it is missing or wrong. Commits on the branch from before the cycle are left as they are. Outsource is still being built, so no instance writes the stamp yet (tehas#2276).
- `state/analytics.db` gains `runs.contractor_id`, the contractor that ran a cycle, inside schema 4: a file written by 0.30.x gains the column, empty, the first time it is opened, and `tehas analytics copy` carries it. It stays empty until outsource ships (tehas#2276).
- With outsource on, the contractors show where a person and a program look: `tehasbot status` writes `live/contractors.json`, `tehas status` prints an `outsource:` line and says of each running cycle whether it is outsourced to a contractor or in-house, `tehas status --json` has an optional `contractors` object (with a new sample, `api/status.outsourced.json`), and the MCP server has `factory_contractors`, served to dashboard keys too. With outsource off nothing changes: no file, no field, no line and no tool. Outsource is still being built, so no factory has it on yet (#2277).
- The Protolab can take a zip named by address and sha256, `Zip: <address> sha256:<hex>`, from the hosts of the new `TEHAS_PROTOLAB_ZIP_HOSTS`, empty by default. Bytes of another sha256 are refused, redirects are followed only on those hosts, and the zip is held to the limits of an attached one. The feature `protolab-zip-url` is still being built: `TEHAS_PROTOLAB_ZIP_URL=on` stops every command with 78, and `tehas api --json` lists it in `flags` as `false`.
- `tehas prototype file` opens a ticket for the Protolab with the ticket text, a `Zip:` line and a `Spec: <link> sha256:<hex>` line, and labels it `tehas:prototype`, all with the caller's own gh login; a gh signed in as the bot, or a login off `TEHAS_ALLOWED_LABELERS`, is refused with exit 3. Still being built: `TEHAS_PROTOTYPE_FILE=on` is refused with exit 78 and `flags` lists `prototype-file` as `false`.
- The Protolab takes a file only from text an account in `TEHAS_ALLOWED_LABELERS` wrote and nobody off the list edited last, never from a quoted line. Being an owner, member or collaborator of the repository is no longer enough, and the bot's own comments never count.
- A ticket that changed with no new link and no new title, such as after a plain comment, fetches no file again: its page only takes the new time.
- The lean driver is a feature still being built, `lean` in
  `tehas api --json` `flags`, switched by the new setting `TEHAS_LEAN`. It
  stays off in this release: `TEHAS_LEAN=on` and `TEHAS_DRIVER=lean` stop
  every command with 78 and name the feature, and `tehas work --driver lean`
  exits 78. A start that would run lean (`tehas:lean`, or a retry, outage
  retry or refresh of a lean start) starts nothing: the poll takes the label
  that asked off and says once that lean is still being built. Classic never
  runs in its place. `tehas:classic` and an unlabelled start run classic as
  before. The labels stay in the label set.
- The state store is at schema 17. `install.sh` brings a store of any v0.30 release, or of 15 or 16, forward with every row; the new columns start empty. With outsource on, a job keeps the sha256 of its model proxy token (never the token), so a running job's token still works after the proxy restarts. A contractor's `hello` carries a report (sandbox image id, pi-rukas version, free memory and disk), the store keeps the last one, placement can fit a contractor whose report has the room, and `live/contractors.json`, `tehas status --json` and the MCP tool `factory_contractors` show it. With outsource off nothing writes these columns and status, the live files and the MCP catalog are as before. Outsource is still being built, so no factory has it on yet.

### Adopter action

Nothing to do for the new default. To keep full history in every workspace,
as before, set `TEHAS_CLONE_DEPTH=0` in `instance.env`.

An instance that sets `TEHAS_RELEASE_REPO` to a repository whose releases are
signed with another key can no longer update from it: take the line out to
update from tehas's own releases.

A script or a program that reads these exit statuses reads the new numbers: 3 where it read 1 from `tehas status`, `tehas drain`, `tehas update --check` and `tehas start`, 3 where it read 78 from `tehas check-product`, 78 or 1 where it read 69, 70 or 73 from `tehas analytics`, and 1 where it read 78 from a `tehas setup` whose product check failed.

If a command stops with exit 78 after the update:

- `PI_ENSEMBLE_HOST_ALIASES is not valid`: write each entry as
  `name:address`, such as `models.example:192.0.2.10`.

- `TEHAS_WORK_REPO is not valid`: give an absolute path of letters, digits
  and `._-`, with no slash at the end.

- `TEHAS_HOME is not valid` or `TEHAS_INSTANCE_DIR is not valid`: give an
  absolute path of letters, digits and `._-`, with no slash at the end.

- `<name> is not valid` for a `TEHAS_MODEL_KEY_<NAME>`, `TEHAS_MCP`,
  `TEHAS_MCP_KEYS`, `TEHAS_MCP_DASHBOARD_KEYS`, `TEHAS_ENERGY` or
  `TEHAS_ENERGY_URL`: fix that line of `~/.config/tehas/env`.

- `TEHAS_UPDATE_LOCK_WAIT is not valid`: give a whole number from 0 to 300,
  or unset it.

- `holds a $ or a backtick` from `tehas disk` or `tehas setup`: write the
  value itself in that file, such as `TEHAS_HOME` or `TEHAS_SCRATCH_DIR` in
  `instance.env`.

A limit file edited by hand with `cycles` such as `1.0` or `01` now holds
every start as `unreadable`: run `tehas limit set` to write it again.

Files linked by a member or collaborator who is not in `TEHAS_ALLOWED_LABELERS` leave the Protolab at the first pass after the update. Add the person to the list, or have an allowed account link the files.

An instance with `TEHAS_DRIVER=lean` in `instance.env` must take the line out
or set it to `classic` before updating, or every command stops with 78. Take
`tehas:lean` off any issue that should run, so it runs on classic.

## v0.31.0 (2026-11-17)

### Changes

- `scripts/verify.sh` says what a step did not check: the name lint with no
  `scripts/check-generic.names` reads `skip  the names in platform files
  (no names list)` instead of `ok`, and the shell step reads `skip` with the
  reasons its runner gave when the runner reported checks it did not run, as
  it does for a missing shellcheck. A step that checked everything still
  reads `ok`, and one that failed still reads `FAIL`.
- The pass the gate keeps per tree now knows what the run could see. The
  private names list is hashed as itself, which `git add -A` cannot do
  because git ignores the file, and so is `CI`: a pass made without the list
  is not replayed once the list is there, and a plain pass is not replayed
  under CI. `cargo fmt --version` and `cargo clippy --version` join the tools
  the key holds, so a pass made on a toolchain without rustfmt or clippy is
  not replayed on one that has them.
- The timed refresh scan is gone. `tehasbot refresh` runs only as
  `tehasbot refresh --pr N`, which asks for the refresh of one pull request;
  without `--pr N` it exits 64. `tehas-refresh.timer` and its service are no
  longer installed, and `install.sh` stops, disables and removes them on a host
  that has them. `TEHAS_REFRESH_CONFLICTS` and `TEHAS_REFRESH_EVERY` are no
  longer settings. `tehas api` no longer lists the features `refresh-conflicts`
  and `refresh-pr-sweep`, no longer has `refreshScan`, and its text no longer
  has the `refresh     scan` line (#1977).
- The dispatcher starts every refresh request it finds, with or without
  `"asked": "pr"`, after the same start checks. Nothing holds a request for a
  setting any more, so `refreshHold` names only an image that cannot refresh.
  The refresh lane keeps its room while a request waits or a refresh runs, and
  each container's CPU share and pids limit now count the lane's slots on every
  host, not only on one with the scan turned on (#1977).
- A planning turn that ends after a person closed its issue is dropped: the
  poll reads the issue's state before it posts, and a closed issue gets none of
  the turn — no plan, no boxes, no question — with its session closed and one
  line in the log saying so. A state that cannot be read holds the post to the
  next poll rather than closing the session on an answer GitHub did not give
  (#2214).
- The cycle end, the attachment fetch, the top view and the state move run their
  programs and reads under a bound. The cycle end reads only the tail of the run
  log for its diagnostics. The fetcher child, the `gh` reads of the issue, the
  `tehasbot top` publisher's child, the `stty`/`getconf` helpers of the view, and
  the `systemctl --user` and `tar` calls of `tehas state pack` and `unpack` each
  run within a time bound that stops them when they never answer, so one hung
  program no longer waits forever. What pack and unpack refuse, and the output
  and exit statuses of the answering programs, are unchanged (#2228).
- The importer of an older tehas's records no longer reads a value it cannot
  read as a plausible one. A `filed` entry that is not a string or not an issue
  URL, an `rc` or `turns` that is negative, an `options` list of more than the
  20 `plan-end` keeps, and a branch that is not a branch of that issue each hold
  the file with a line naming the value, as a record with a malformed `answers`
  list already did. Before, such an entry was dropped, a negative number became
  no number, a long list was cut, and a bad branch became no branch (#2234).
- `store journal-open` answers a row whose stored action arguments are not a
  JSON object with `"args_unreadable": true` and no `args`, so a reader cannot
  take an unreadable action for one that took no arguments. A readable row is
  unchanged (#2234).
- `analytics report` reads the counted columns of the `samples` table
  carefully, so one cell of the wrong type leaves its own figure out instead
  of ending the report. A REAL in `paused` is no pause, a cell that is not
  text in `held` names no hold, and a word in `in_line`, `planning` or
  `running` is no count: the sample is then not counted for the availability
  or the planned line that depends on it, and the report publishes. Before,
  such a cell ended the whole report: `analytics report` and
  `analytics report --json` both failed with an error and exited 70. The `at`
  and `watts` columns are read as they were, so a bad cell in either of them
  still ends the report (#2243).
- The git configuration a cycle's container is given now counts its own keys.
  `GIT_CONFIG_COUNT` is the number of `GIT_CONFIG_KEY_<i>` entries the container
  is given, built in one place, so a guard key added later cannot be dropped by
  git because its number was not raised. The variables a container is given are
  the same as before, in the same order (#2247).
- The two `tehas:` kind labels are spelled in one place. `Kind::label` is a
  `const fn` and the constants that name the improvement and prototype labels
  are built from it, so a rename reaches every command at once (#2250).
- The MCP server reads the header line of its two published snapshots,
  `sessions.jsonl` and `outcomes.jsonl`, under the crate's read bound. A file
  whose first line is longer than the bound is answered `could not be read`
  with no path and no content in it, instead of that line being buffered
  first. The bound is the header's alone: the entry lines of the same files
  are still read without one (#2252).
- An imported park whose own record gives no reason takes the reason of its
  cycle's history line through the list of end reasons, so a status the store
  does not know is recorded as `unknown` in the park as it is in the cycle
  (#2257).
- The planning polls write and read the outcome of a turn carefully. The
  document is written to a sibling of `state/plan-N.json.out` and renamed into
  place, and the sibling is now made new rather than opened over what already
  holds its name: a leftover of a turn that died between the write and the
  rename is taken away first, so the document a later poll reads is the one
  this keep wrote and not the leftover's bytes. A link or a directory under
  the sibling's name is left where it stands and the keep fails naming the
  file, since to follow it would write through a name the run does not own;
  the poll then says so and the next poll tries again. Reading the outcome is
  guarded the same way: the file is taken as a regular file under the size the
  console shares with its readers, so a link, a directory, or a file that grew
  past that bound is no outcome, which is the answer the poll already gives for
  a turn that left no words of its own (#2259).
- `tehas setup` rebuilds the sandbox image when it is not on the pi-rukas commit the host follows, so `check-product --sandbox` no longer gates in an older image (#2287).
- The manual pages carry structured data for search and answer engines: each page as an article with a breadcrumb, and the questions on the Pi software factory page as an FAQ. The front page names the licence, the author and the source repository (#2288).
- `/sitemap.xml` gives each page a `<lastmod>` date: when its file last changed on the host, and for the front page the last update to a new version (#2289).
- `/llms-full.txt` serves `llms.txt` and the whole manual as Markdown in one text, for agents that read a site in one fetch (#2290).
- `/favicon.ico` serves the site icon instead of a 404 (#2291).
- A call whose output could not be read (a failed or panicked pipe reader) is no longer taken for a program that printed nothing: the poll's line says the answer could not be read and the call is asked again, instead of a "garbled" store answer or a gh read settled with no retry. Output with a byte that is not UTF-8 is kept, with the byte replaced, rather than lost whole.
- When the state store is busy as a cycle's container starts, `tehas work` asks it once more a second later before it lets the cycle run without the image on the cycle's record, and its line now names the image id the container runs.
- A start no longer deletes the workspace kept beside it before the newer one is in its place, and says when it replaces one; it names what a killed cycle left (container id, kill counts, signal, an outlived container) before it clears it, and says when a log it writes cannot be written.
- A drained factory says what frees it. While `tehas drain` holds the factory,
  the dispatcher's hold line ends `; tehas limit clear starts the factory`, and
  `tehas update` that ended well on such a factory prints one line last naming
  the same command and saying this version has run no cycle yet. A limit that
  merely holds every slot, and one that expired, keep their words; the new line
  of an update changes no exit status, and `--check` and `--pending` print
  nothing new (#2229).
- `TEHAS_DRIVER` in the instance chooses the driver an approved start runs
  when no label chooses one: `classic`, the default, or `lean`. With `lean`,
  the new label `tehas:classic` from an account in `TEHAS_ALLOWED_LABELERS`
  runs that issue on classic, read from the label's events as `tehas:lean` is.
  An issue that carries both labels starts nothing, and the poll says why once.
  The park of a refused lean start under `TEHAS_DRIVER=lean` asks for
  `tehas:classic` instead of asking for `tehas:lean` to come off (#1099).
- A lean start takes `needs-human-attention` off with its other labels:
  `work-lean` takes no `--restart`, which is what clears it for classic.
- The front page title and heading say tehas is open source.
- A retry of a lean cycle starts it: `work-lean` is no longer given
  `--restart`, which it does not take, so the image's answer no longer refuses
  the start with exit 78 ("the flag `--restart`"). Every cycle is a fresh
  clone, so a lean run has no state to discard; classic restarts are
  unchanged.
- A refresh whose conflict check judged nothing no longer runs: when the read of
  the merge runs out of time, when git cannot be started, when the request's
  record holds no pull request or a head that is no commit, when git writes no
  tree object, or when it answers a status that is no answer, `tehas work` exits
  78, says which of them in the cycle log and writes no note, so no container
  starts. A merge that is clean runs as before, and so does one made by a git
  that has no such read of its own, with what git said in the log (#2227).
- A product's install, or the sandbox's push check, that cannot open its
  preflight log says that, with the path of the log and the fault of the system,
  and stops the start with 78. Neither ends as exit 127, with the lines of the
  step before it quoted as its own output, and the install's fault is no longer
  told as a sandbox that refused to push (#2227).
- `scripts/test.sh` names the paths it was given when none of them holds a test file or a script to lint, so a runner probe such as the lean driver's can see which path it refused. The exit status stays 3.
- Who may authorise work no longer depends on how GitHub spelled the account.
  One rule reads a login everywhere: gh's `app/<slug>`, REST's `<slug>[bot]`
  and GraphQL's `<slug>` are the same account when the poll weighs a start, a
  millwright's comment or the factory's own pull requests, and one rule reads
  `TEHAS_ALLOWED_LABELERS` wherever it is read, so a name is matched the same
  way by `tehasbot status`, `tehasbot pause` and `tehasbot protolab` as by the
  poll. A label event whose `created_at` is there but is no text is now read
  the strict way everywhere: the answer says it cannot be read and the poll
  holds the start, instead of reading the event as one with no time and
  ordering it ahead of the stamped ones (#2230).
- A factory can turn outsource on. With `TEHAS_OUTSOURCE=1` and the
  repositories of `TEHAS_OUTSOURCE_REPOS`, its state store holds the
  contractors, the jobs, each issue's outsourced attempts and the one-time
  invite codes, and the store answers the verbs that move a job through
  `offered`, `running`, `stopping`, `finished`, `released` and `lost`, with a
  row of history for every change. A job whose contractor goes quiet past
  `TEHAS_OUTSOURCE_TIMEOUT` is lost `TEHAS_OUTSOURCE_GRACE` seconds later, a
  contractor that lost one is given no new job for `TEHAS_OUTSOURCE_REST`
  seconds, and an issue that lost `TEHAS_OUTSOURCE_RETRIES` of them runs
  in-house. The state store moves to schema 15: the update lays the five tables in
  every store, empty. `store init --outsource` and `store migrate --outsource`
  turn the feature on in the store; without the flag every verb of it is
  refused and writes nothing. `tehas state load` moves the five tables with
  the rest of a copy and refuses a store that holds a job. Nothing sends a job to
  a contractor yet: no installed command calls these verbs, so turning the
  setting on changes nothing about what the factory does.
  [The settings table](/tools#instance-settings) and
  [Features](/features) say what is built.
- With `TEHAS_OUTSOURCE=1` the factory can run `tehas-proxy`, the model proxy
  of outsource: a contractor asks it for the model with its job's token, and
  the factory forwards to the endpoint it has configured. The real key never
  leaves the factory. The proxy reads the contractors and jobs from the state
  store, passes a streamed reply as it arrives, counts requests per contractor
  and per job, forwards only the model paths a cycle needs, and never logs a
  body. It listens on `TEHAS_OUTSOURCE_PROXY_ADDR` (`127.0.0.1:8090`), and
  `TEHAS_OUTSOURCE_PROXY_IDLE` (`900`) bounds a silent stream; it must be longer
  than `TEHAS_OUTSOURCE_TIMEOUT` or every command stops with 78. With
  outsource off nothing changes (#2273).
- A person's `tehas:ready` after a parked cycle and an automatic refine starts
  the issue again. GitHub can cut an issue's label timeline right after the
  label its last cycle started on, and the poll then read that old approval and
  skipped the issue on every poll with "its approval of ... started a cycle
  already". A candidate whose newest `tehas:ready` or `tehas:blocked` on the
  page is no newer than the approval of its last start now has its label events
  read whole.
- `tehasbot github-token --check` reads every page of the GitHub App's installation repositories, so an app installed on more than 100 repositories no longer reports that it does not reach `TEHAS_REPO`.
- The sandbox image no longer leaves a root-owned npm cache in `/home/vscode/.npm`, where npm in a cycle failed with `EACCES`. The image build stops if root owns anything there.
- A cycle's `manifest.json` starts with `"version": 1`, the format it is written in. A field is only added within a version.
- The attachment checker, the dispatcher and the Protolab read attachment links by one rule and fetch them by one fetch. Nothing else changes in what they take.
- `tehas setup --labellers` is now `--labelers`, spelled as the setting it
  writes, `TEHAS_ALLOWED_LABELERS`. The old spelling exits 64 and names the
  new one.
- `tehas setup --token-file` and `--app-installation` are gone. Both are now
  unknown options: each exits 64 and says why.
- `tehas analytics export <file>` is now `tehas analytics copy --to <file>`,
  with the same copy and the same `--json` object. The old form exits 64 and
  names the new one.
- `tehas pause` takes its reason as `--reason TEXT`, as `tehas freeze` and
  `tehas limit set` do. A bare reason exits 64 and names the flag.
- `tehas update` keeps no internal exit status 99. Its console verbs `args`,
  `gate` and `prepare`, used only by the updater of releases before 0.25, are
  gone; 1.0 updates from 0.30.x.
- `tehas status --json`: where a running cycle's step is moves into one object, `running[].progress` (`step`, `stepNumber`, `stepTotal`, `round`, `roundLimit`, `stepSince`). It is driver-specific and may change in a minor release. The schema now names `readOnly`, which the object already printed, and a third sample, `api/status.readonly.json`, shows it.
- `tehas history --json`: the list is `runs`, not `cycles`: it holds cycles and planning turns. Where the step a cycle ended in was moves into `runs[].progress` (`step`, `stepNumber`, `stepTotal`, `round`), driver-specific like the one of status. `tehas export --json` prints `runs` too, and each `history.json` of an export directory carries `progress`.
- `tehas export` writes `export.json` at the top of the export directory, `{"version": 1}`, the layout of the directory, and `tehas export --json` gains the same `version`.
- `tehas start --json`: the approval's sums are `bodySha256` and `titleSha256`, camelCase like every other `--json` object.
- `tehas refresh --pr N --json` (and its old name under `tehasbot`): the head is `headSha`, and the object gains `"api": 1`, as every other `--json` object has.
- `tehas disk --json` and `live/disk.json`: `generatedAt` is now `time`, the word `tehas status --json` uses for when an answer was written. The MCP tool `factory_disk` answers `time` too.
- The MCP tool `factory_disk` serves no path of the host: `dockerRoot` is gone, a file system's `paths` are roles (`home`, `docker`, `tmp`, `scratch`), and a place's `path` is its path under the instance's home, or its name alone outside it. A file system's `why` names a path by its role, and a `mount` that is a device path or a network export is left out. `tehas disk --json` and `live/disk.json` keep the absolute paths for a person on the host.
- Nine settings have new names: `TEHAS_INDEXING` is `TEHAS_SITE_INDEXING`, `TEHAS_ANALYTICS_SRC` is `TEHAS_SITE_ANALYTICS_SRC`, `TEHAS_ANALYTICS_SITE` is `TEHAS_SITE_ANALYTICS_NAME`, `TEHAS_ANALYTICS_COOKIE` is `TEHAS_SITE_ANALYTICS_COOKIE`, `TEHAS_CONCURRENCY` is `TEHAS_WORKSTREAMS`, `TEHAS_TICKET_CONCURRENCY` is `TEHAS_MAX_CYCLES`, `TEHAS_REFRESH_MAX` is `TEHAS_REFRESH_MAX_PER_PR`, `TEHAS_OWNER` is `TEHAS_ASSIGNEE`, and `TEHAS_INDUSTRY_VERSION` in `~/.config/tehas/env` is `TEHAS_MANAGER_VERSION`. The values are the same. The old manager name is ignored rather than refused, so a factory whose manager still writes it keeps running, without the version in its health.
- Auto sizing is removed: `TEHAS_CONTAINER_MEMORY`, `TEHAS_CYCLE_CPUS` and `TEHAS_CYCLE_CEILING` are gone, `auto` is refused for `TEHAS_MAX_CYCLES` and `TEHAS_SLICE_CONTAINERS`, and `tehas status --json` no longer has `room.slots`.
- `TEHAS_BOT_LOGIN`, `TEHAS_MILLWRIGHT_LOGIN` and `TEHAS_GITHUB_APP_INSTALLATION` were ignored with a warning and are now refused: the GitHub App gives both logins and the installation is looked up.
- Every setting row of `api/renames-1.0.tsv` still set in `instance.env` or `~/.config/tehas/env` stops every command with 78 and a line that names the new key or why the old one went. `tehas update` and `tehas update --check` list every such line before anything is installed and install nothing until the instance is clean.
- The health file's `checks.industry` is `checks.manager`, the MCP tool `factory_status` serves `manager` in place of `industry`, and the front page footer says `manager vX.Y.Z`.
- Every switch setting takes `on`, `off`, `1` and `0`; the manual and the
  example instance write `on` and `off`. `1` and `0` keep working, and
  `TEHAS_ANALYTICS` now takes them too. Any other value stops every command
  with exit 78, as before.
- `TEHAS_ENERGY` is a switch like the others: `on`, `off`, `1` or `0`. Any
  other value stops every command with exit 78.
- Optional features are named in one registry, each either shipped or still
  being built. A feature still being built cannot be switched on: its switch
  set to `on` stops every command with exit 78 and names the feature. In this
  release `outsource` is still being built, so `TEHAS_OUTSOURCE=on` (or `1`)
  is refused and `tehas-proxy` stays off.
- `tehas api --json` has a new `flags` object, every optional feature and
  whether it is on here (`{"outsource": false}` today), and the word `flags`
  in `features`. `tehas api` prints a `flags` line.
- `tehas api` feature words: `store-copy` is now `state-copy`;
  `refresh-pr-starts`, `refresh-pr-lane` and `refresh-pr-json` are folded
  into `refresh-pr`; `host-message-health` is folded into `host-message`.
  `api/renames-1.0.tsv` lists each.
- `tehas refresh --pr N [--json]` is the public way to ask for the refresh of one pull request. `tehasbot refresh --pr N` stays as an alias through 1.x and prints the same words and object (#2009).
- A refresh finds the factory's own `gh` with no login `PATH`: it puts `~/tehas/shim` and `~/tehas/bin` first before it reads GitHub, and says `gh not found` when no `gh` can be run (#2009).
- `tehas github check` checks the GitHub App's token, and `tehas github writes` prints the GitHub writes of the last day. They replace `tehasbot github-token --check` and `tehasbot github-writes` in the manual and in `tehas setup`; the old forms still work.
- `api/renames-1.0.tsv` lists the renames of 1.0, one row each.
- The MCP server's cycle `status` lists exactly the words a cycle can carry: it adds `not-started`, `stopped`, `parked` and `failed`, and drops `completed`, which no cycle said. A word outside the list is served as `unknown`.
- The cycle supervisor can take a job waiter in place of `tehas work`: `tehas-cycle cycle <issue> --runner job` reports a cycle run on another host from the notes and exit status the waiter leaves, and reads no workspace or image of the factory. It is refused with 78 unless the outsource feature is on, and outsource is still being built in this release. In-house cycles are unchanged.
- The improvement loop is gone: `tehasbot improve`, `tehas-improve.timer` and its service, the analyst's prompt and the record each cycle left under `~/tehas/tmp/improve`. `TEHAS_IMPROVE_REPO`, `TEHAS_IMPROVE_RUKAS_REPO`, `TEHAS_IMPROVE_RUKAS_SKIP` and `TEHAS_IMPROVE_MAX_OPEN` are no longer read, and an instance that still sets one of them to a value stops every command with 78 and names it. A blank value, and `TEHAS_IMPROVE_RUKAS_SKIP=0`, are ignored (#1927).
- `TEHAS_CYCLE_REPORT` is no longer read: the cycle's report has one form. An instance that still sets it to a value, `rust` too, stops with 78 and names it; a blank value is ignored (#2194).
- The `cross-project` label is gone from the label list, and the dispatcher no longer holds an issue that carries it. `tehas:improvement` stays, described as a proposal the factory filed: the review files under it, and the millwright still does not start such an issue.
- `install.sh` and `tehas update` stop and disable `tehas-improve.timer` and remove both of its unit files, as they do for the old refresh timer.
- The easy merge is gone, and with it `TEHAS_EASY_MERGE`. It never ran on a
  host: no installed command started it, and every refresh already ran the
  full refresh cycle. Every refresh is now the full refresh cycle, the
  dispatcher no longer marks an approval for an easy merge, and the start
  comment of a refresh is the one of the full refresh. Loading refuses
  `TEHAS_EASY_MERGE` with exit 78 when it is set to 1 or any value but 0.
- `tehas api` no longer lists the old names of the millwright: the field `fixer` and the feature word `fixer-grant` are gone from `tehas api --json` and from the feature line of `tehas api`.
- tehas updates a host from v0.30.0 or later only. The state store migrates a database from schema 12, the one v0.30.0 wrote, and refuses an older one with a line that says to update to a v0.30 release first. `install.sh` asks it before it copies anything (`store migrate --dry-run`), so such a host stops with exit 78, nothing installed, and the database is left as it was. The store's tests migrate the stores the v0.30 releases made.
- `store import` is gone, and `install.sh` no longer imports the record files a tehas before the state store kept under `state/`: a v0.30 install imported them. A poll that still finds one stops with 78 and says to move it out of `state/`.
- `install.sh` no longer takes a home without the `.tehas-home` marker for tehas's by the files an older install left: every install since v0.30.0 writes the marker.
- `analytics.db` at schema 2 or 3 is no longer migrated: it is kept aside under its version, as any other version is. v0.30.0 wrote schema 4.
- The manual, the MCP tool descriptions and the footer code describe the program that runs a factory by its role instead of by a product name.
- A write to GitHub that timed out or got a 5xx answer is no longer sent again blindly: the action journal keeps it as `unknown`, and a poll reads GitHub for it (a comment by its body, a label by name) before it is sent again; a cycle's report reads it back itself before its next try. A comment whose post timed out after GitHub took it is no longer posted twice, and a park question is no longer followed by a second, plain park comment (#1754).
- The state store moves to schema 16. `install.sh` and `tehas update` migrate it as usual.
- The millwright's old name `fixer` is gone from what tehas answers. The state store's schema 16 writes `millwright` in every row that still said `fixer`, so `tehas history` names one word. The `plan.json` of `tehas export` loses the duplicate `answers[].fixer`; read `answers[].millwright`. The MCP session tools answer `millwright` for an old run and no longer take `fixer` as a `how` filter.
- The release workflow also publishes signed prereleases: a tag `vX.Y.Z-alpha.N`, `vX.Y.Z-beta.N` or `vX.Y.Z-rc.N` is built, signed and published as a GitHub prerelease, never as the latest release. `scripts/tag-release.sh --pre alpha|beta|rc` tags the next one.
- `tehas update` reads alphas and betas beside release candidates and orders them alpha, beta, rc, then the release. A plain update passes over every prerelease; `tehas update --to <tag>` installs one by name.
- `tehas status --json` names the commit the installed release was built from in `versions.platform.commit`, and the health file's `checks.platform` carries it.
- The gate workflow runs on pull requests into `main` and pushes to `main`
  only. A pull request onto a release train runs no gate; the train's pull
  request into `main` gates the batch.
- The release workflow builds and signs on a clean GitHub-hosted runner and
  installs its own Rust, jq and minisign at pinned versions.
- The release job signs only after a person approves its run: the signing key lives in the repository's `release` environment. `SECURITY.md` says how to report a vulnerability privately.
- With `TEHAS_MILLWRIGHT_EPICS=1`, the millwright's label on a sub-issue whose edit record could not be read no longer starts it: the label comes off and the issue says the record could not be read, as when an outsider changed its text.
- One rule says which setting names are secret: a name that holds TOKEN, SECRET, PASSWORD, PASSWD, KEY or CREDENTIAL, in any case. The console's mask and `tehas review` use the same rule.
- `tehas review` takes a setting of a documented family, such as `PI_ENSEMBLE_MODEL_CODE_REVIEW_SPECIALIST`, when the image lists the family, instead of stopping with exit 78.
- The MCP tool `factory_console` masks the console tail it returns, as the log tools do.
- The pinned ctx7 moves from 0.11.0 to 0.11.1.

### Held back

- Node 26.13.1 is out, a new major version. `host/versions.env` keeps 22.23.5: the move is a person's call.

### Adopter action

None.

If the scan was on, make sure something else asks for refreshes with
`tehasbot refresh --pr N`, such as the industry that runs the factory: after
the update nothing looks for conflicts on its own. Take the
`TEHAS_REFRESH_CONFLICTS` and `TEHAS_REFRESH_EVERY` lines out of
`instance.env`. A value they took before still loads and does nothing; any
other value stops every command with 78.

None.

None.

Run `tehas labels` to make and pin `tehas:classic`. Until it is pinned, an
application of it counts as nobody's, and a start under `TEHAS_DRIVER=lean`
over it starts nothing. Nothing else changes unless you set `TEHAS_DRIVER=lean`.

Nothing to do. `store init --outsource` and `store migrate --outsource` take
the new flag, but `install.sh` and `tehas update` do not pass it yet. Setting
`TEHAS_OUTSOURCE=1` in `instance.env` today is only validated and loaded: the
store stays off until a release passes the flag, and `tehas update` turns off
a store that was turned on by hand with `store migrate --outsource`. The
settings of the feature and their defaults are in
`instances/example/optional.env`.

Nothing in `instance.env` changes. Change scripts and notes that call the old
forms:

- `tehas setup --labellers "a b"` to `tehas setup --labelers "a b"`

- `tehas analytics export <file>` to `tehas analytics copy --to <file>`

- `tehas pause <reason>` to `tehas pause --reason "<reason>"`

- drop `--token-file` and `--app-installation` from `tehas setup`

A program that reads `--json` objects of tehas reads the new names. Every renamed field is a row of `api/renames-1.0.tsv`.

- `tehas status --json`: read `running[].progress.step` and the other step fields under `progress`, not on `running[]` itself.

- `tehas history --json` and `tehas export --json`: read `runs`, not `cycles`, and the step of a line under `runs[].progress`.

- `tehas start --json`: read `approval.bodySha256` and `approval.titleSha256`.

- `tehas refresh --pr N --json`: read `headSha`, not `head_sha`.

- `tehas disk --json`, `live/disk.json` and the MCP tool `factory_disk`: read `time`, not `generatedAt`.

- The MCP tool `factory_disk`: `dockerRoot` is gone; read the roles in `filesystems[].paths` and the home-relative `full.places[].path`.

Before you update, edit `instance.env`: rename `TEHAS_INDEXING=` to `TEHAS_SITE_INDEXING=`, `TEHAS_ANALYTICS_SRC=` to `TEHAS_SITE_ANALYTICS_SRC=`, `TEHAS_ANALYTICS_SITE=` to `TEHAS_SITE_ANALYTICS_NAME=`, `TEHAS_ANALYTICS_COOKIE=` to `TEHAS_SITE_ANALYTICS_COOKIE=`, `TEHAS_CONCURRENCY=` to `TEHAS_WORKSTREAMS=`, `TEHAS_TICKET_CONCURRENCY=` to `TEHAS_MAX_CYCLES=`, `TEHAS_REFRESH_MAX=` to `TEHAS_REFRESH_MAX_PER_PR=` and `TEHAS_OWNER=` to `TEHAS_ASSIGNEE=`. Take out any `TEHAS_CONTAINER_MEMORY`, `TEHAS_CYCLE_CPUS`, `TEHAS_CYCLE_CEILING`, `TEHAS_BOT_LOGIN`, `TEHAS_MILLWRIGHT_LOGIN` and `TEHAS_GITHUB_APP_INSTALLATION` lines. Have the program that manages the factory write `TEHAS_MANAGER_VERSION=` in `~/.config/tehas/env` instead of `TEHAS_INDUSTRY_VERSION=`. A program that reads `checks.industry` or `factory_status.industry` reads `manager` instead. `tehas update --check` lists every line still to change.

- In `instance.env`, take out `TEHAS_OUTSOURCE=1` (or set it to `off`):
  outsource is still being built and the line now stops every command.

- In `~/.config/tehas/env`, if `TEHAS_ENERGY` holds a value other than `on`,
  `off`, `1` or `0`, set it to `on` (sample the mesh) or `off`.

- A program that reads `tehas api --json` and tests for `store-copy`,
  `refresh-pr-starts`, `refresh-pr-lane`, `refresh-pr-json` or
  `host-message-health` tests for `state-copy`, `refresh-pr` or
  `host-message` instead.

A program or script that runs `tehasbot refresh --pr N` keeps working, and can move to `tehas refresh --pr N`. A person runs `tehas github check` and `tehas github writes` from now on.

Take `TEHAS_IMPROVE_REPO`, `TEHAS_IMPROVE_RUKAS_REPO`, `TEHAS_IMPROVE_RUKAS_SKIP`, `TEHAS_IMPROVE_MAX_OPEN` and `TEHAS_CYCLE_REPORT` out of `instance.env` before you update: with any of them set to a value, every command stops with 78. The update removes the timer. `~/tehas/tmp/improve` and `~/tehas/logs/improve.log` are left on the host; remove them when you no longer need them. The `cross-project` label stays on GitHub until you delete it.

Take `TEHAS_EASY_MERGE` out of `instance.env`. A line set to 1 stops every
command with 78 until it is gone; a blank value and `TEHAS_EASY_MERGE=0` are
ignored.

A program that reads `tehas api --json` reads `millwright` instead of `fixer`, and checks for the feature `millwright-grant` instead of `fixer-grant`.

A host on a release older than v0.30.0 updates to a v0.30 release first (`tehas update --to v0.30.6`), then to this one.

A reader of `tehas export`'s `plan.json` that reads `answers[].fixer` reads `answers[].millwright`. An MCP client that filters `factory_sessions` by `how: "fixer"` filters by `millwright`. `api/renames-1.0.tsv` lists the renamed key and the `how` value.

## v0.30.6 (2026-11-15)

### Changes

- The pinned ctx7 moves from 0.8.2 to 0.11.0.
- `scripts/verify.sh --changed` now runs the shell tests that drive the built
  programs for a change under `console/`, and every shell test for a change to
  `console/core/` or a crate it reaches. The pick used to name only the files
  holding `console/`, `t_store` or `t_attach`, so a change to the cycle, the
  dispatcher or the console skipped the tests that run them through `t_cycle`,
  `t_dispatch` or `t_console` (the headless runner, the container's argument
  lists, the settings), and a change to the settings library reached only 68 of
  the 160 shell tests. A cycle quotes this step as its proof, so a regression
  there could pass it. (#1759)
- `tehasbot health` no longer reads `state/industry/alerts.json`, the alerts
  file tehas-industry wrote into a factory: `checks.industry` holds only
  `version`, an industry alert no longer makes the health `warn`, and the MCP
  `factory_status` answer drops `industry.alerts`, `alertsTime`,
  `alertsStale` and `alertsUnreadable`. The schema and sample of the file are
  gone from `api/` (#1972).
- The banner at the top of the front pages shows only host messages, from
  `tehas host-message` (#1972).
- The host bridge has no `notices` field. An answer that still carries one is
  read as before and the field is ignored (#1972).
- `tehas store park-show` answers `cap`, the cap that stopped the parked run,
  read from the same `cycle_history` row its `park_reason` already comes from.
  A park with no history row answers `null`, as `park_reason` does (#2203).
- A start that was refused before anything ran is no longer reported as a
  failed cycle. `tehasbot cycle` ends such a start as `refused` instead of
  `unknown`, and `/health` leaves a `refused` ending out of `checks.failed` and
  says nothing of it as the last cycle's end. Nothing of the start ran, so
  nothing of it failed: a host whose last start was refused reads `pass` again.
  The park comment, its Retry boxes and the park's reason are unchanged, and
  `cycles.end_reason` still holds `unknown`. (#2206)
- A `Retry` box ticked on a park no longer starts a cycle that stops at
  `existing-pr-detected`. When an open pull request closes the issue, the poll
  holds the issue the way it holds a `tehas:ready`: nothing starts, the box is
  unticked, and a note on the issue names the pull request and says to merge or
  close it. (#2207)
- When an issue carries `tehas:question` and none of the comments the poll read
  carries the question it has on record, the poll now says what holds the issue
  and what clears it: `skip #N: its question is not among the last 100
  comments; tehas:question is set and no comment carries the question, so the
  issue waits until its open points are answered or the label is taken off`.
  The old line read as a comment-ordering problem, but the label is the hold
  and a new comment does not lift it.
  [troubleshooting](/troubleshooting#a-tick-in-the-park-comment-starts-nothing).
  (#2208)
- When `tehas-cycle finish` pushed `finish/issue-<n>` but could not open the draft pull request, or could not read its URL, the refusal now says the branch stands on the remote and that it must be given a pull request by hand or deleted before finish is asked again.
- `tehas labels` now also makes `tehas:improvement` and `cross-project`, the two labels the improvement loop applies, with their colours and descriptions. A test fails when a program names a label that `host/labels.tsv` does not have.
- The dispatcher reads the record that a refresh hold was said from the same path and at the same length its writer uses, so the two can no longer drift apart and a hold be said again on every poll.
- `factory_issue`, `factory_sessions`, `factory_session` and `factory_failures` of the MCP server answer a tool error naming the file when `status.json`, `running.json` or `health.json` is there but cannot be read, instead of answering as if the issue were listed nowhere or had no links.
- `factory_failures` counts runs with no outcome on record in `outcomesUnknown` rather than under an invented `unknown` outcome, and lists runs with a version missing after every pair that names both versions.
- A cycle's scratch directory under `TEHAS_SCRATCH_DIR` is now named by one rule in the code, used by the mount, the disk watch and the cleanup, so the three can no longer point at different directories.
- A cycle that hands off at the cap `lens-fix-reposition` with its review's findings still open now says why it parks, as one at `awaiting-human-merge` already did, instead of parking with no reason given.
- `factory_disk` answers `stale` when the published reading is more than three hours old, and refuses a `disk.json` of another `api` or with no file system instead of answering it as a healthy host.
- The egress proxy logs a connection it drops on its own side (a head that never came whole, a failed write, an accept that failed) and tells a name that does not resolve from one with no address.
- `factory_log`: a plain read masks the log only as far as the piece it returns instead of the whole file, so `size` is given only by a read that reaches the end of the file. `factory_search` keeps only the lines that match while it reads, and checking a log's name no longer compiles a pattern on every call.
- `tehasbot mcp serve` now reads `TEHAS_MCP_KEYS` and `TEHAS_MCP_DASHBOARD_KEYS` with the same rule as the MCP server before it starts the container: every line is read and any whitespace separates keys, so the check no longer passes a list the server then refuses, or refuses one the server would take.
- The dispatcher and the dashboard now read `state/pause.json` through the same reader as `tehas pause` and the health page. A link at that name whose target is gone, or a flag that names a key twice, now holds every start instead of reading as no flag.
- The keys and words of a poll's `slots` object are named once, in the shared core crate: the dispatcher writes them from that list, `tehas status` checks them against it, and a test holds `api/status.schema.json` to it. A bound word added in one place and not the others now fails the tests instead of dropping `room.slots` from `tehas status --json` without an error.
- With `TEHAS_WORK_DESCRIBE=1`, `tehas work` now says which way the descriptions of the images went wrong: describe failed, describe could not be started (nothing was attempted), or its end could not be read (it is killed, and whether it wrote them is not known). It used to print "could not be written" for all three.
- A planning turn whose container was killed or never started, before the runner wrote its session record, no longer deletes the record the previous turn kept. The retry the issue is offered now resumes the session instead of finding it gone.
- The list of state labels that tidy takes off a closed issue is now checked against `host/labels.tsv`: a label added to the table must be declared either a state or one a closed issue keeps, or the tests fail.
- The preview sweep lists containers by their whole id and removes one only by a 64-character id: a short hex word, which Docker would take as a prefix of some other container's id, is skipped.
- `scripts/test.sh` given paths with no test file and no linted script among them now exits 3 instead of passing, and `scripts/verify.sh --changed` prints a `skip` line for the shell tests in that case instead of `ok`, so a green step always means checks ran.
- The factory header of the default design shows the tehas logotype beside the logo mark, with FACTORY in small capitals next to it. The pixel design is unchanged.
- The gate is green again: the label table test knows the improvement loop's two labels.
- The pinned Pi moves from 1.5.0 to 1.5.2.

### Adopter action

Update the industry that runs the factory to a release that writes no alerts
file before updating tehas. A `~/tehas/state/industry/alerts.json` left by an
earlier industry is no longer read and may be deleted. A host that shows a
message on the factory does it with `tehas host-message`.

None. The next `tehas update` runs the labels step, since the table changed.

A client that reads `size` from a plain `factory_log` answer that has `next` takes it from the last piece or from a gzip read.

## v0.30.5 (2026-11-14)

### Changes

- The slots line of `tehas status` and the dispatcher's hold line no longer say `host-bound, no reading` for a host whose CPUs or slice answered but hold less than one cycle or two containers: they name the reading and say `at the floor`, and `room.slots.*.bound` is `cpu` or `memory` there instead of `host`.
- `tehasbot store publish --health` no longer leaves the outage marker behind when a failing health report cannot be written, so `/health` keeps answering from the report that is on disk; a marker that cannot be removed is now reported as `remove live/health.down`, not as a write.
- `tehas clean` reads the sizes and creation times of the images it weighs with one `docker image inspect` per step, instead of one or two per image.
- The names of the issue lists in `live/status.json` are now defined once and shared by the writer, the health page, the analytics sampler and the MCP server, so a rename can no longer silently zero the queue counts.
- `tehasbot clean` stops measuring one path after a million names or ten seconds, so a huge build tree no longer holds up the rest of the pass. A size cut short there is logged as `at least <n> bytes`, and so is the run's closing total; the path is still removed.
- The gate now fails when a program of the Cargo workspace is missing from install.sh's list, the release build or the release tarball's flags, unless it is named as not installed with a reason. `tehas-merge` is named so: it is built and tested but not installed yet.
- The gate's line for the workspace's tests now counts what ran, as in `ok    the workspace's tests (827 passed, 3 ignored, 41 test binaries)`, and the gate fails when `cargo test` exits 0 but prints no `test result:` line, so a green no longer hides a run in which no Rust test ran.
- `scripts/test.sh` stops with exit 2 and `test.sh: cannot start <file>: <reason>`
  when a test file's task process cannot be started, instead of skipping it and
  letting a record already on disk for that file read as a pass.
- `scripts/verify.sh --changed` prints a `skip` line for the shell tests when the change holds no test file and no shell script to lint, instead of an `ok` line for a step that ran nothing. `scripts/test.sh` given only such paths now exits 3 rather than 0.
- `tehas update` from releases runs the new version's settings check under a limit of 120 seconds and reads at most 64 KiB of what it says; a check that runs out of time or says more stops the update with nothing switched, instead of waiting and growing without end.
- A `TEHAS_` key that could not be searched for in the new version's tree is no longer reported as unknown to it; it gets a warning of its own.

### Adopter action

None.

## v0.30.4 (2026-11-14)

### Changes

- The poll holds starts while the sandbox cannot push. While
  `state/push-fault.json` is on record and younger than ten minutes the poll
  starts no cycle and logs `holding: the sandbox cannot push: <git's line>
  (<login>)` once, so every ready issue does not fail the same push check in
  turn. Past ten minutes the poll starts as it did before, and a start whose
  push check passes takes the fault off again. Running cycles, planning turns
  and refreshes are not held by it (#2129).
- `tehas-cycle finish` now reads every page of the open pull requests before it pushes, and refuses when the list cannot be read whole, so an issue's pull request past the first 100 no longer lets it open a second one.
- `store load --from` no longer says a cycle is running when a cycle lock under `state/cycles` cannot be probed: it still refuses, and now says it cannot tell whether a cycle runs, with the probe's reason.
- Removing a label no longer reports success when gh failed for another reason whose message happens to contain the words "not found": only an HTTP 404, or a reason that is exactly "Not Found", counts as the label already being gone.
- The split of a container's words into its limits and its security options is made in one place, and a cycle whose limits are not the expected fourteen words now refuses to start (exit 78) instead of moving words between the two lists.
- A running cycle whose lock file or `state/cycles` directory was removed is no longer shown as lost after two minutes of quiet; only a lock file found free marks it lost.
- `tehas work` says again when the heartbeat or the publish of the live view fails in a new way or fails again after working, instead of once per cycle.
- A cycle that did not start now says why, in the poll's log and in the comment on the issue: the exit code of the unit's start, a start that ran out of time, a state store that stayed busy or failed during the wait, or a unit that started and put no attempt on record.
- A planning turn whose `systemctl` cannot be asked now counts as still running, so the dispatcher no longer reports it as cut off while it may be at work. A `state/cycles` that cannot be listed now counts as cycles that may be running: the code index is left alone and auto-finish holds its records.
- `tehas update` now fails with exit 1 and names the file when it cannot remove the record of follow-up steps after the last one ran. It used to exit 0 and leave the record, so `install.sh --check` stayed red and the next update ran the same steps again.
- A planning turn whose unit `systemd-run` accepted but which never took its lock or ended within the start wait is now logged as `could not start the planning turn` and its session ended as not started, instead of being reported as running.
- When the poll cannot mark a pull request as refreshing, the ERROR line that refuses the start now ends with GitHub's reason (for example `HTTP 404` for a missing label, or a rate limit).
- A status command run by the poll that fails or is killed at its bound now logs `WARN: the status command ... exited <n>` (or `was killed at its bound or did not start`) instead of passing in silence, and the health warning names the command and how it ended.
- A cycle's history row and park record keep the pull request number when GitHub spells the repository's owner or name in another case than the settings, or the address ends in a slash. Before, the number was dropped without a word and the run showed no pull request.
- The `verify` and `release-gate` workflows check the runner's cargo, rustc, rustfmt and clippy before the gate runs. A runner without them now fails with one error that names the runner and the missing tools, instead of a failure in every Rust test that reads as the change's.

### Adopter action

None.

## v0.30.3 (2026-11-14)

### Changes

- A cycle whose sandbox cannot push now records the fault in
  `state/push-fault.json`, ends its start as `push-fault`, and posts a short
  "no cycle" comment with the git line instead of parking the issue with retry
  boxes; the issue keeps `tehas:ready` so a person can retry after they fix the
  host (#1741).
- The settings tests now fail when the example instance names a setting with no rule, or when a retired setting is still kept or still has a rule.
- The dispatcher stops with exit 78 when `TEHAS_ISSUE_TYPES` is malformed, instead of reading it as unset and polling by the label alone, which missed issues marked by their issue type.
- `tehas plan` now refuses a container whose `/tmp` size is not a whole number of megabytes, as `tehas work` already did: both commands check the container's limits and security options with one shared check beside the code that makes them.
- The dispatcher no longer settles a journalled sub-issue link as done when the record names no readable sub-issue id: the action stays open with a warning, and only a linked row with the same id counts as proof. A journal line for an action with no intended time now says "of unknown age" instead of "0s old".
- A refine turn whose refine brief cannot be read no longer starts on the issue's text alone: the dispatcher logs an ERROR naming the file and starts nothing. A next planning turn that cannot set up its keep directory or answer file names the path and the reason, and a workspace sweep that cannot look at a leftover warns and no longer reports the issue's leftovers as removed.
- A start that `tehas work` refuses with 78 because the sandbox image gave no capabilities answer, lacks what the cycle is given, or the workspaces' directory was not made by tehas now names that cause in its park comment, from the new note `state/cycles/<issue>.refused`. Before, only the run log on the host said why.
- `tehas help dispatch` and the poll's `tehas:blocked holds it` log line now name the millwright, not "the fixer", as the account whose `tehas:blocked` label and blocker comment count besides an allowed account, as the dispatcher and the manual already had it.
- A cycle stopped by its container's process limit now says what that limit was and which settings it follows (`TEHAS_TICKET_CONCURRENCY`, `TEHAS_SLICE_CONTAINERS`), in its park comment and in the reason on its record; `TEHAS_SLICE_CONTAINERS` is now among the settings a cycle's record keeps.
- `TEHAS_VERIFY_TIMEOUT` now also bounds the whole gate on a cycle's combined tree: tehas passes it to pi-rukas as `PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS`, which before was left at pi-rukas's own 30 minutes whatever the instance set, and a cycle's record of its settings shows the number in effect.
- The health line for idle polls over their budget now says what tripped it: for each figure over, the median of the last hour's idle polls in the units of `TEHAS_POLL_BUDGET`, the budget, and how many of those polls were over it. `store poll-idle --budget` adds `over_polls` with those counts.
- The "no resources" hold now says why the model endpoint check failed: `refused the request with HTTP 401` (or the code it got), `could not be asked: curl could not be run`, or `does not answer` only for an endpoint that gave no answer, in the dispatcher's log, `live/dispatch.json` and `tehas status`.
- When the attachment checker gives no answer before a start, `tehas work` now says why: it did not answer within 60 seconds, it exited with a status, or its answer could not be read. The comment on the issue and the line in the cycle's log no longer report a slow or failed check as a broken manifest or approval record.
- A provider key in `models.json` gives a container a variable only when it reads as `$TEHAS_MODEL_KEY_<NAME>`, the same rule that refuses the file at load: a key such as `$PATH` no longer names a variable on the container's command line.
- A cycle's record no longer gives a `capReason` that only repeats the cap word: a cap the driver gave no words for reads `no evidence from the driver`, and memory kills in the container are said in the `capReason`, the cycle's `err.txt` line and its console file.
- A dispatcher poll that ends on comments, an edit record or pull requests it could not read now names that read, `ERROR: unreadable comments of #7`, and adds gh's own words when a gh call is what failed (`: gh api graphql failed: HTTP 502`). Before, it logged `ERROR: gh api graphql failed` even when no gh call had failed.
- The dispatcher judges a quiet cycle (stop, ask again, or leave it to a person) on the poll's own clock in both halves of the poll, so a slow state store can no longer make it act on a different instant than the one it decided on.

### Adopter action

None. An instance that raised `TEHAS_VERIFY_TIMEOUT` above 1800 now gets that bound on the combined tree too; check that `TEHAS_WORK_TIMEOUT` leaves room for it.

## v0.30.2 (2026-11-14)

### Changes

- The manual gives the right `tehas work` exit statuses: the by-hand run of an issue now says what the runner's own statuses are (0 merged, 10 and 11 a handoff, 20 aborted, 21 interrupted, 30 a crash or the runner's own limit, 40 refused) and what exit 2 means, instead of the 0, 1 and 2 it used to name, which read a handoff as a failure and an abort as nothing.
- The commands pages list every command: `tehas panel`, `tehas host-message`, `tehas mcp key`, `tehas state copy --to` and `tehas state load --from` in the list of a person's commands, `tehasbot mcp serve` and the unit `tehas-mcp.service` in the list of what the units run, each with a line and a link to the page that describes it.
- `tehas tidy` is named by its right name: the command that takes the state labels off closed issues is `console tidy run`.
- A test says every command `console/src/front.rs` routes for `tehas` and `tehasbot` is named in a command block of the commands pages.
- The manual and the example instance give the current review bar, build count
  and pi-rukas follow rule (#1768). The review severity pages say the bar is
  HIGH, pi-rukas's default since v0.14.50, where some of them said MEDIUM; the
  `TEHAS_BUILD_TIMEOUT` row says install.sh builds seven programs, each with at
  most two attempts, where it said four attempts in all; the `tehas update`
  help, `bootstrap.sh` and the bootstrap page say the sandbox image and the
  host's pi-rukas clone move to the commit `PI_RUKAS_FOLLOW` names, not to a
  branch's head.
- `instances/example/optional.env` is the reference for the optional settings:
  it gained the lines it was missing, `TEHAS_BUILD_TIMEOUT`, `PI_RUKAS_FOLLOW`,
  `PI_RUKAS_IMAGE_DIGEST`, `TEHAS_ENERGY_SOURCE_URL`, `TEHAS_MILLWRIGHT_APP` and
  `TEHAS_GITHUB_APP_ID`, and the Commands page points at it beside
  `instance.env`. A test keeps every optional setting of the loader's table
  listed there.
- The offline install of the new-project page names no release: it uses a
  `<tag>` placeholder and says where the newest tag comes from. README marks
  `.pi/settings.json` optional and describes `api/` as the schemas and samples
  of the factory API's JSON objects.
- The overlap hold is gone: `TEHAS_OVERLAP_HOLD`, the `[paths: ...]` match
  the dispatcher ran on an issue's body, its read of the running cycles'
  branches and the store verb `paths-overlap`. To keep two issues that change
  the same files apart, a host holds one of them out of the start order with
  `tehas order set --only` (#1951).
- `tehas start <n>` approves issue n for a start from the host, with no label and no GitHub account of its own. The approval is a row of the state store of its own kind, `host`, and binds the issue's title and text. The next poll starts the issue under the usual rules: the slots and the limit, a pause, blockers, an open pull request, a park and the start order. Nothing starts at once. `tehas start <n> --clear` takes back an approval no cycle has used, and `--json` answers with what was recorded. The start comment, `tehas history` and `tehas status` say the cycle was started from the host, and the millwright's retries and finish asks rest on it as on a person's label. `tehas api` lists the feature `host-start` (#1967).
- The state store is at schema 14: `cycles.how` may say `host`. `install.sh` migrates the store and keeps every row.
- `tehasbot refresh --pr N --json` prints one object,
  `{asked, pr, issue, head_sha, why}`, on standard output for exit 0, 3 and
  1, so a caller reads why a refresh was declined without parsing standard
  error (#1978).
- `tehas api` says whether the timed refresh scan is on: `refreshScan` in
  `--json`, and a `refresh     scan on|off` line without it. A new feature
  name, `refresh-pr-json`, marks a release that has both (#1978).
- When a signal stops a cycle, a gate's end line that matches no started run no longer closes another run that is still going: the `verify-aborted` lines now name the runs that were really cut short.
- A cycle whose log could not be read is no longer reported as "no step started": `tehas work` says the stream could not be read and leaves no `.nostart` note.
- Lines of a cycle's log that are no JSON, such as a line cut when the container was killed, are counted in `progress.json` (`unparsed`) and named in `tehasbot cycle`'s log instead of vanishing.
- A cycle's failed-end record (`state/cycles/<issue>.end-failed.json`) whose `attempt`, `tries` or `said` is missing or of the wrong type is no longer read with a stand-in value: the poll and `tehas status` treat it as unreadable, so a damaged record cannot re-arm the poll's tries or show "0 of 3 tries made".
- The end of a cycle refuses a facts record with no repository, start time, current time or signal flag, instead of reporting a false runtime or outcome and writing to an empty repository path.
- A work cycle whose token renewer cannot start (for example `libexec/tehas-cycle` missing after an interrupted install) is no longer run silently without one: the cycle is refused and the work log says why.
- `TEHAS_GITHUB_RENEW_EVERY` must be a positive whole number of seconds; a value such as `5m` or `0` now fails the settings load with exit 78. Before, a malformed value was silently replaced by the default of 300 seconds.
- A cycle whose end-failed record cannot be written, or whose earlier record cannot be removed, now ends with exit 70 and an `ERROR` line that names the file and the error, instead of exit 0 and a bare warning.
- A cycle's `progress.json` now says `"from":"bad-result"` when the run left a result with something in it that gives nothing for the issue (another schema version, no JSON, a link, or no entry with the issue's number), instead of reading the same as a run that wrote no result, which stays `"progress"` (no file, or an empty one, as a runner that crashed or never started leaves it).
- The cycle's facts no longer read `.pi/work-state` from the current directory when the workspace path is not absolute, as an unset `TEHAS_WORK_DIR` left it.
- The report of an ended cycle refuses facts that hold no whole number for the exit status, the start or the time, instead of reading 0 and taking the success arms; a store answer that is not an object reads as "malformed", not as an answer.
- Describing an image that cannot be read leaves "not described: the image could not be read" instead of sending empty bytes to the model.
- The cycle reads an issue's entry of the runner's result one way everywhere: the timeout note on the issue, the record of a failed end and the report now describe the same run when a result file holds more than one, and none of them takes an issue number written as a fraction.
- `tehas work`: the end line of a cycle that ended at a cap now says when the progress file could not be written or read, instead of showing a bare cap or a reason left by an earlier run, and says when the driver's log could not be read for diagnostics.
- `tehas work` no longer leaves the note of a runner that never started (`state/cycles/<N>.nostart`), nor its "no step started" line in the error file, when the container wrote a result it could not read: the note now means the result file holds nothing, as the manual says.
- `tehasbot cycle` now says when the `.nostart` note of a cycle that wrote no result is a link, could not be read, or holds no exit status of 1 to 999. A note that could not be read still parks the cycle as `runner-never-started`, with its exit status said as not known.
- A cycle whose container was killed with 137 from outside, out of memory or otherwise, goes on record with the cap `container-killed`, a `capReason` naming the step and the memory kills, and a line in `console.txt` and `err.txt`.
- A cycle that died after `commit-pr` now finds its pull request when the driver names the branch in a later event rather than as a step, so its record and comment name the pull request it opened.
- `instances/example/optional.env` documents `TEHAS_GITHUB_RENEW_EVERY`.

### Adopter action

- An instance that sets `TEHAS_OVERLAP_HOLD` to a value now stops every
  command with 78 and is told to take the line out; a blank value is ignored.
  Take the line out, and hold an issue with `tehas order set --only` instead.

If an instance sets `TEHAS_GITHUB_RENEW_EVERY`, make sure it is a whole number of seconds, such as `300`.

## v0.30.1 (2026-11-13)

### Changes

- The store no longer runs its whole-file check when a command only opens it to
  read, and the dispatcher no longer prunes the analytics database on every poll.
  Both were paid about ten times in each two-minute poll, on a file neither of
  them can change. A damaged store is still refused: every verb that writes meets
  the check before it changes a byte, and `store check` still answers for the file
  (#1769).
- `tehas disk --full --json` prints what the daemon still holds back. The count
  of stopped containers and the list of them, which before came only from a run
  that also published, are now part of `--full` itself: a reader that must not
  write the host asks for both figures with the flag alone. The command's own
  reads still write nothing, and `--publish` is still the one form that does.
- The answer of `tehas disk` has a JSON Schema and two samples in `api/`:
  `disk.schema.json`, `disk.sample.json` for the plain answer and
  `disk.full.json` for the one with `full`. A program that reads the object can
  copy the samples into its own tests.
- `tehas update` no longer hangs at its end when a sandbox build ignores the
  TERM of its time limit: every call the update bounds is now killed 60 seconds
  after its limit, and a call's output stops being read a few seconds after the
  call itself exits, even if something it started still holds the output open.
- `tehas stop` now also clears a cycle's `.disk`, `.comments` and unfinished `.runner_exit.new` / `.status.new` notes, and a new cycle clears the unfinished `.new` notes an earlier one left. Every step that clears a cycle's notes reads one list, so a new note cannot be missed by one of them.
- With `TEHAS_OVERLAP_HOLD=1`, a start that goes ahead because a running cycle's branch could not be read is now logged (`#N starts unchecked for overlap: ...`). Before, it looked the same as a start that overlapped nothing.
- `tehas index` now fails (exit 1, with a warning naming the file) when the index was built but its record `state/index.json` could not be written, instead of reporting success. The tip is noted as failed, so the dispatcher's poll no longer runs the indexer again at the same commit on every poll.
- A park owed a refine whose record the dispatcher cannot read is no longer skipped in silence every poll: one with no time its cycle began is logged as a skip and spent like any other refusal, and one with no readable issue number is logged as a WARN line.
- `analytics outcomes` (and the MCP tool `factory_outcomes`) no longer drops runs from `failureKinds` and `parkReasons`: a kind or reason that is recorded but is not a valid word now counts under `unrecognised`, and runs that share one second are each counted in every map.
- A store refusal of one read inside a batched poll read (such as a busy database) is now read with its own word and exit, as the single call reads it, so a transient lock skips that one issue instead of ending the poll as an unusable store.
- A retry that is refused before its container runs (a failed push check or install, a product with no gate, a stop) now puts the stopped cycle's workspace back at `~/tehas/work/<name>-<issue>`. Before, the refused start left its own empty clone there and the finished workspace under `.before-retry`, which the end of the cycle then removed.
- A new `tehas:ready` on a parked issue whose park question is no longer on record now starts the cycle. Before, the label was held on the unchanged body while every box of that park was refused, so only an edit of the body could restart it.
- A cycle's read of its issue from GitHub before it starts is now bounded: each of its three tries ends after 60 seconds, so a `gh` that never answers no longer holds the issue's lock and a slot until the unit's 8-hour limit. The refusal line now says how the last try ended.
- The text tehas posts to an issue, a park or a planning question, is now masked by the same rules as the console: provider keys, bearer values, passwords in any URL and any `*KEY*`, `*PASSWD*` or `*CREDENTIAL*` assignment are hidden there too.
- A preview whose state file cannot be written now says why on standard error (the directory, `pull.json` or `state.json`, with the system's error) instead of failing without a word.
- Every GitHub call of the improvement loop now ends after 300 seconds, so a `gh` client that stops answering no longer holds the run, and its lock, until the unit's 90-minute limit.
- A cycle's start no longer waits without end on Docker before its start on record: the read of the sandbox image's pi-rukas commit is cut after 30 seconds, and a daemon that has not answered by then costs only the commit, so the start goes on record well inside the dispatcher's 300-second wait instead of holding the issue's lock past it.
- CI now installs the pinned node of `host/versions.env`, checksummed, before the gate, so the front page's tests run on every pull request and in the release gate instead of printing a `skip` line.
- `tehas drain` says on stderr when the poll's lock could not be tried at all, instead of reporting it only as a poll that held its lock for the whole wait. It still reports not drained in that case.
- `analytics plan` now refuses an empty `--rc` as a usage error instead of recording a plan with no exit status; the issue number, `--at` and `--rc` are checked by the workspace's one whole-number rule.
- `install.sh --check` also checks the owner and mode of
  `~/.config/tehas/env` and `~/.config/tehas/instance-dir`: a file another
  account can write is a finding, as for `instance.env`.
- The indexing container runs with no capabilities and `no-new-privileges`.
- Text the host posts drops control and invisible characters, and the release
  notes `tehas update` prints do too.
- `console gh` counts the attached forms of `gh api` options, such as
  `-X=POST` and `-fbody=x`, as writes.
- The mask hides each key of `TEHAS_MCP_KEYS` on its own, not only the whole
  list.
- A `tehas:finish` the poll ignores no longer counts toward the three asks a
  poll runs, and no longer keeps a failed end from being finished by the poll.
- The poll reads every open pull request for the hold on a closing keyword,
  not the newest 100, and `tehasbot refresh` reads them all before it removes a
  request. More than 5000 open pull requests is a read that failed.
- The note that a `tehas:blocked` hold has cleared counts as said only when
  the bot wrote it.
- Every service in `host/systemd` sets `NoNewPrivileges=yes`, and `tehas-mcp`,
  `tehas-top` and `tehas-energy` have `MemoryMax=256M`. The cycle's unit
  passes the issue to its shell as an argument.
- The docs server runs as the edge router does: a read-only root, every
  capability dropped but `NET_BIND_SERVICE`, and `no-new-privileges`.
- The dashboard draws a link from the queue file only when it is a web
  address.
- With `TEHAS_EGRESS=1`, the push check and the install of the product's
  dependencies before a cycle are on the cycle's network too.
- The product's `.pi/settings.json` in a workspace is read only as a plain
  file of at most 64 KiB; the manual names the files the host reads there.
- A bounded call of the poll holds no more of a program's answer than its
  ceiling.
- The issue titles and bodies a cycle posts through the relay are masked as
  the console masks a log, and their `@` mentions notify nobody.
- The mask and the store's check share one list of token shapes: the mask now
  hides Slack tokens, AWS key ids, JWTs and private key blocks, and the check
  also knows a JWT.
- The MCP server's `factory_events` cursor hashes the masked start of a log.
  A cursor from an earlier version is taken once as a replaced log: that log
  is read from its start and named in `gaps`.
- The MCP server closes a connection whose answer is not read within 10
  seconds and one more for each 128 KiB of it.
- The egress proxy sends a plain `http://` request with the `Host` of its
  allowed target, not the one the client sent.
- The sandbox base image is built from pinned inputs: ubuntu by digest, and
  node, gh, bun and rustup at the versions and checksums of `versions.env`
  rather than from install scripts. pi, ctx7 and parallel-cli come from the npm
  trees in `host/npm`, which `install.sh` now installs to `~/tehas/npm`. The
  first stage builds with `RUST_VERSION` instead of stable. A change to any of
  these pins asks for a sandbox build.
- After an easy merge, a pull request that conflicts again is refreshed the easy
  way again, and one whose named check went red gets the full refresh. The two
  rules of #1031 were there but read nothing: `history-show` answered no easy
  mark for a refresh row, so every refresh after the first easy merge took the
  full path, and the PULL query never asked for the checks of a pull request, so
  the red-check rule could not see a check. A cycle's easy mark now lives on the
  approval of its start, is answered by `history-show`, and is kept past the
  keeping of a later start and past the end of a cycle that never ran, so the
  record of a host still says which start ran as an easy merge and never offers
  the same easy merge twice (#1751).
- With `TEHAS_REFRESH_CONFLICTS` other than 1, a refresh request the timed run of `tehasbot refresh` wrote (one without `"asked"`) no longer waits for good. The timed run exits at once with the setting off, so the dispatcher sweeps such a request itself at each poll, whatever the room: it drops one whose issue is closed or no longer waits for a merge, or whose pull request is closed, merged, moved, no longer conflicts or is no longer one the rule keeps, and `refreshHold` clears in the poll that drops the last one. A request whose issue or pull request could not be read stays. `tehas api` lists the feature `refresh-pr-sweep`. The usage of `tehasbot refresh` no longer says drafts are left out: they are kept as any other pull request (#1973).
- `scripts/tag-release.sh` no longer tags a release whose changelog section lists no changes. A section with an Adopter action of "None." and no `### Changes` lines under it used to pass; the tagger now refuses it, names the section it read and tags nothing.
- The dispatcher's read of the last poll report, and the cycle's read of the runner's progress when it ends at a cap, now use the shared bounded reader: a link, or a file larger than 1 MiB, counts as no report instead of being read whole.
- A planning turn whose reply adds images is no longer refused when only the removal of the session's earlier image directory fails: the new images are in place, and the leftover `.old` directory is named on stderr. A swap that does fail now says which step failed and the OS error.
- The runner, the report, finish and the dispatcher now decide by one rule whether a pull request belongs to an issue. Before, a body such as `Resolved #7` or `does not fix #7` counted for one and not the other, so finish could open a second pull request, or refuse one, where the report saw the cycle's own.
- The GitHub token renewer no longer waits so long between asks that the token runs out: `TEHAS_GITHUB_RENEW_EVERY` is capped at 540 seconds, which keeps the token valid through one failed ask, and a value that is not a whole number above 0 falls back to 300.
- `finish` no longer hangs on a git or gh call whose program left a process holding its output open: the call's streams get the grace after it ends, a call stopped at its bound says so in the refusal (a program that died of a signal keeps its own words), and the grace after TERM ends as soon as the call does.
- A cycle's stall, time-limit or `tehas stop` note that could not be written or read is now said: the watch records a lost note in the cycle's error log, and the end report warns of a note it cannot read or that holds no count of seconds, instead of reporting the run as one that was never stopped.
- A cycle's token renewer no longer hangs on a token command that never ends: one renewal is stopped after 60 seconds, with what it started, logged as a failed renewal and retried after 30 seconds, and a stop of the cycle ends the renewer at once even while a renewal runs.
- A cycle that hands off with its pull request open is moved to `tehas:awaiting-merge` only when its progress says the review held nothing (`reviewHeld: false`). A progress file that is silent on the review, not JSON or missing now parks the issue with a warning and a comment saying so, instead of releasing it or claiming the review ran out of rounds.

### Adopter action

Nothing is needed for the rows: every write of the analytics program prunes the
tables it just wrote. The poll's run of `analytics prune` was also the only
automatic sweep of the `analytics.db.schema-<version>` files a migration leaves
beside the database, and the only `PRAGMA optimize`. Both are `analytics prune`
alone, and it now runs only when asked:

```
~/tehas/libexec/analytics prune
```

If `install.sh --check` names `~/.config/tehas/env` or
`~/.config/tehas/instance-dir`, make it the tehas user's own and writable by
no one else (`chmod go-w`).

With `TEHAS_EGRESS=1`, a product whose install fetches from a host outside the
proxy's list now fails its install before the cycle starts: add that host to
`TEHAS_EGRESS_HOSTS`.

The next `tehas update` rebuilds the sandbox image. The build passes the npm
trees as a named build context, so it needs Docker's BuildKit builder (buildx),
which the base build already needed.

## v0.30.0 (2026-11-13)

### Changes

- The console's operations (setup, update, clean, health, flags, stop, the store
  calls and the modules they share) are a library of their own in
  `console/ops/`, which builds and tests alone. Commands, output and exit
  statuses are unchanged; the help of `tehas disk`, `tehas limit`, `tehas pause`
  and `tehas resume` names the new source path (#1806).
- With `TEHAS_REFRESH_CONFLICTS` other than 1 and `TEHAS_REFRESH_SLOTS` above 0, a refresh `tehasbot refresh --pr N` asked for runs in the refresh lane, not in a cycle slot. The lane is kept only while such a request waits or a refresh runs, and the pull requests marked `tehas:refreshing` are listed and their stale marks cleared at those times too. A request without `"asked"` keeps no lane. With `TEHAS_REFRESH_SLOTS=0` refreshes take cycle slots as before. `tehas api` lists the feature `refresh-pr-lane` (#1877).
- `tehas-cycle finish` counts only the factory's own open pull requests, as the poll does: one on a branch of the repository that the bot or an account of `TEHAS_ALLOWED_LABELERS` opened. A pull request from a fork, or from any other account, that names the issue no longer stops it. It reads the list through GraphQL and refuses when `TEHAS_ALLOWED_LABELERS` names no account.
- A running cycle is stopped for a merged or closed pull request only when
  that pull request is on its issue's own branch, `feature/issue-N`. A pull
  request on another branch whose description says `Fixes #N` no longer stops
  the cycle of #N.
- The poll decides a cycle's end from the host's own record. A push or a pull
  request that only the cycle's result says failed is on record and in
  `tehas status`, but the poll no longer finishes it on its own: it waits for
  `tehas:finish`.
- A cycle whose result names a provider outage is parked under its cap and
  waits for a person, with a retry box. It is no longer started again on its
  own. A park recorded as `provider-outage` by an earlier version keeps its
  one retry.
- A refused `tehas:finish` tells the issue the rule's own words. What git or
  gh said goes to `dispatch.log` on a line of its own.
- `tehas labels` makes `tehas:prototype` and pins it in `~/tehas/state/labels`
  with the granting labels. The Protolab puts no ticket at the prototype stage
  while the label under that name is not the pinned one, and does not publish
  a title changed after the labelling by an account outside
  `TEHAS_ALLOWED_LABELERS`. With `TEHAS_ISSUE_TYPES`, who set the type is
  checked by user id as well as login.
- `tehas update` on a host that updates from its checkout
  (`TEHAS_UPDATE_FROM=git`) updates only the default branch of origin. A
  checkout on another branch, or one whose `origin/HEAD` is not set, now
  changes nothing and exits 1. To install another branch, run `./install.sh`
  in the checkout by hand.
- The command printed for root when `/usr/local/bin/tehas` is not current now
  reads `sudo <root-owned copy>/bootstrap.sh dev <user>`. The bootstrap page
  says to run `bootstrap.sh` as root only from a copy root owns, never from
  the tehas user's checkout or `~/tehas/current`.
- `TEHAS_MILLWRIGHT_APP=<slug>[bot]` in `instance.env` names a second GitHub App the factory trusts as its millwright in place of its own app. The load gives it to `TEHAS_MILLWRIGHT_LOGIN`; the factory still acts as its own app, whose `tehas:ready` then counts as any outsider's. A value that is not `<slug>[bot]` stops every command with 78. A `TEHAS_MILLWRIGHT_LOGIN` line still warns and is ignored.
- The business front page no longer draws a "Token use" table from the host
  bridge, and `tehas api` no longer lists the feature `host-bridge-tokens`. A
  host bridge answer that still carries `tokens` is read as before and the
  field is ignored. The factory's own analytics of its cycles stay (#1968).
- The factory floor's work order no longer shows the runs, tokens and time of
  live tickets: `tehasbot status` no longer writes `live/orders.json`, the
  analytics program has no `orders` command and the docs server no longer
  serves the file (#1968).

### Adopter action

On a host where `tehas:prototype` already exists, the labels step of the
update says `not pinned: the label tehas:prototype (<id>) was there before
with no pin` and stays owed. Check on GitHub that it is your prototype label,
add the line `tehas:prototype<tab><id>` to `~/tehas/state/labels`, and run
`tehas labels` again. Until then the Protolab lists no ticket.

On a host with `TEHAS_UPDATE_FROM=git`, check that the platform checkout is on
origin's default branch and that `origin/HEAD` is set:
`git -C ~/tehas/platform remote set-head origin --auto` sets it. Before root
next runs `bootstrap.sh`, make root's own copy as the bootstrap page says
(`sudo git clone <the platform repository> /opt/tehas`) and run it from there.

A `live/orders.json` left by an earlier release is no longer read or served
and may be deleted.

## v0.29.0 (2026-11-13)

### Changes

- The manual's by-hand commands for the docs server and the edge router read `. ~/tehas/env.sh` first (#1697). The four `docker compose -f ~/tehas/edge/...` lines of `host.md` ran compose straight, and compose takes `TEHAS_DESIGN`, `TEHAS_INDEXING`, `TEHAS_ANALYTICS_*` and `TEHAS_HOST_ADDR` from the environment: recreated from a shell that had not sourced `~/tehas/env.sh`, a host of `TEHAS_DESIGN=pixel` came up in beesknees26 and the ports bound to `127.0.0.1`. `test/manual_test.sh` now fails when a line of the manual runs compose over a file of `host/edge` with no `. ~/tehas/env.sh` on that line or on the line before.
- The settings table of the manual has a row for every setting the loader takes. Five were missing: `TEHAS_CYCLE_LOGIN`, which the load refuses with 78 and a row now says so; `TEHAS_SCRATCH_DIR`, `TEHAS_TOP`, `TEHAS_UPDATE_FROM` and `TEHAS_RELEASE_REPO`, each described in prose elsewhere and now listed beside the rows they belong with. `TEHAS_ENERGY_SOURCE_URL` has a row too. A new test, `test/settings_table_test.sh`, reads the loader's table in `console/core/src/settings/rules.rs` and fails when one of its settings has no row in the table, or a row names no setting (#1698).
- A retried cycle is no longer reported by an earlier attempt's closed or
  merged pull request. The end of a cycle took the bot's pull requests of its
  branch with no bound on when they were opened, so a retry that parks before
  it opens one could be reported as `pr-closed` or `merged` by the pull request
  of the attempt before it: the issue got the wrong comment, and a failed cycle
  was recorded as merged. A closed or merged pull request now counts only when
  it was opened at or after the second the cycle took its lock, as the
  dispatcher already does, or it is the pull request a refresh was approved
  for. An open pull request on the branch still counts whoever opened it
  (#1747).
- A review of a branch whose newest commit is older than a week no longer reviews the whole history. It says there is nothing new and starts no container, as a branch whose record already names the tip does. A git that cannot read that week is said, and the run exits 2 without reviewing (#1750).
- A GitHub write that times out no longer holds the poll. A call that runs out
  of time is TERMed and KILLed as a process group, so a `gh` the shim started
  and left behind does not keep the poll's pipe open and keep the poll from
  running again (#1755).
- The long-lived logs are rolled past a size cap. `store upkeep`, which `tehasbot clean` runs once an hour, now cuts `logs/dispatch.log`, `logs/review-timer.log`, `logs/refresh.log` and `state/github-writes.log` by copy and truncate when one is over 64 MiB, keeping one `.1` copy of it. Nothing is renamed, because the dispatcher's unit and every cycle hold their log open for append. The cap is one figure for the four, with no setting for it, and the store's answer names the logs it cut under `rolled`. A log that is a link, a directory, empty or not there at all is left alone (#1757).
- A poll that finds the dispatcher's lock held leaves
  `state/dispatch.again` alone. It used to remove that ask before it looked at
  the lock, so a second poll started while one ran dropped the ask of the
  running one and the freed slot waited for the 2-minute timer instead of
  `tehas-dispatch.path` starting a poll when it ended (#1758).
- host.md's store restore no longer gives steps of its own, which paused the
  factory and deleted the database's `-wal` and `-shm` while the poll, health,
  energy and the MCP server still ran: a paused poll writes the store every two
  minutes. The page links [Backups and
  restore](/operating#backups-and-restore) instead, which drains, stops
  `tehas-*.timer`, `tehas-*.path`, `tehas-energy.service` and
  `tehas-mcp.service`, swaps the copy, runs `tehas state check` and starts them
  again. The copies `install.sh` makes before a migration are called
  `tehas-<schema>-<time>.db` there, the name the store writes (#1766).
- The dashboard's files are compressed and cached. The docs server sends every
  answer compressed, and the dashboard's scripts and stylesheets are installed
  under a name that holds the hash of their own bytes and served `immutable`,
  while the pages keep their names and are served `no-cache`. A browser now
  asks about a page and reuses what it has of the files it names, and a new
  install is seen at once because a changed file gets a new name. Files read
  with Range requests (the console of a running cycle, and the health page) are
  sent uncompressed, as before. The theme stylesheet, the fonts and the logos
  keep their names. (#1811)
- Each release carries the rules of the instance settings as `api/settings-rules.json`, what the new `console settings rules --json` prints, so a tool with no factory can check `instance.env` values. `tehas api` lists the feature `settings-rules` (#1879).
- A renamed GitHub App no longer leaves the factory under its old login. The login in `~/tehas/state/github/login` was looked up once and kept for good, so after a rename a cycle listed its pull requests by a login that names nobody, found none, and parked a pull request that waited only for a merge as `needs-human-attention`; its title then read `HALT: `. Each new token now asks GitHub for the app's login and rewrites the file when it changed.
- The factory no longer writes the titles of its pull requests. The `WIP: ` and `HALT: ` prefixes are gone: a poll and a cycle's end no longer set them, `console pr-title` is removed, and `tehas api` no longer lists the feature `pr-title`. The labels of the linked issue carry the state: `tehas:running`, `tehas:awaiting-merge` and `needs-human-attention`. The open pull requests on the poll's first page are read with only their number and body, which is all the hold on a closing keyword reads (#1921).
- An easy merge is no longer refused because the branch changed files of its
  own. The merge of a conflicting pull request checked what its merge commit
  changed against the files that conflicted, and read that with
  `git diff <head> <commit>`, which also names every file the branch changed
  since the branch point and git merged clean. A pull request that conflicts
  in one file while the branch moved any other was therefore refused almost
  always, and the cycle fell back to a full refresh. The check now reads the
  commit with `git diff-tree --cc`, which names only the files the merge
  itself wrote (#1746). That read also asks git not to quote names, so a file
  under a directory whose name is outside ASCII is still recognised as the file
  it is, instead of being refused as one nobody asked for.
- A stopped cycle shows as stopped on the live pages, not as running and then
  lost. `cycle-end --stopped` and `--refused` set only the end on the record:
  they wrote neither the closing heartbeat the page reads nor a row among the
  ten ends, so a cycle stopped after it had sent a heartbeat was published as
  still running until it went quiet for two minutes, and as `lost` from then on
  on every publish until the issue started again. Health, the dashboard and the
  MCP sessions named a lost cycle where a person had stopped one or the
  supervisor had taken a start too late. The two ends now write the closing
  heartbeat and the ending that a reported end writes, carrying the step and
  the notice of the last heartbeat the cycle sent. `cycle-show` answers
  `heard_at` with the newest heartbeat that said the cycle was at work, so the
  closing row of an end is never the second the issue was last heard from and
  the poll still stops a container that went on after its record was ended
  (#1748).
- A stopped cycle whose docker client hangs gives its slot back after the stop
  wait instead of after 8 hours. The watch bounded the calls that stop a
  container, but not the wait on the attached `docker run` of that container: a
  dockerd that stops answering left the client alive, and the cycle kept the
  issue's lock and its slot and wrote no report until the unit's own time limit
  ended it. The watch now waits `TEHAS_STOP_WAIT` for that client, kills it, and
  says that its container may still run: the poll's reap removes it (#1756).
- After the GitHub App's slug changes, the bot's user id in `state/account-ids` is recorded under the new login before the kept login is rewritten, and the dispatcher finds its own questions by that user id, so a ticked Retry box on a parked issue is acted on again. A question on record written by another account is logged with its author (#1916).
- `tehas order` sets the order ready issues start in: `tehas order set --issues 12,8` starts #12 and #8 first, then the rest lowest number first; with `--only` the rest wait. The order is kept in the state store, so it stays through restarts until it is set again or cleared; `--for` or `--until` give it an expiry. With no order, ready issues start lowest number first. `tehas status` shows the order, `status --json` carries it as `order`, and `tehas api` lists the feature `start-order` (#1918).
- The labels `tehas:urgent` and `tehas:next`, and the settings `TEHAS_PRIORITY_FIELD`, `TEHAS_LOW_GATE` and `TEHAS_LOW_GATE_WAIT`, are gone. A line that still sets one of the three settings stops loading with 78; a blank one is ignored (#1918).
- The state store is at schema 12 (table `start_order`); install.sh migrates it (#1918).
- One reader of the times in the live files. `tehas_core::time::from_iso` is now
  the only parser of `YYYY-MM-DDTHH:MM:SSZ`, and the copies in the console's
  snapshot, the dispatcher's host read and the MCP's tools call it instead of
  each parsing on their own. It checks every separator, wants digits in every
  field with no sign, and refuses a month 13, a day past the month's last day
  (leap years included), an hour 24 and a minute or second 60. A time one
  reader took and another refused now reads the same everywhere: the readers of
  `health.json`, `energy.json`, a cycle's record and a session snapshot refuse
  the same malformed times, so a file with one is stale rather than fresh for
  some tool and unreadable for another.
- The poll reads the comments of every park it may lift in one batched call,
  beside the questions' and the blocked issues', instead of one call per parked
  issue (#1773).
- The install tests run `install.sh` from a fixture built from the checkout's
  tracked files, in the scratch directory of the run, instead of from the
  checkout itself. An untracked file in a working tree no longer changes what
  they report, and an uncommitted edit to a tracked file still does. A case of
  `test/install_fresh_test.sh` pins both (#1800).
- The console's commands (`tehas stop`, `tehas history`, `tehas export`,
  `tehas status`, `tehas state`, `tehasbot health` and the rest) call the state
  store in their own process instead of starting `libexec/store` for each read
  and write. Their output and exit statuses are unchanged, and the program stays
  installed for the scripts, the dispatcher and the cycle (#1807).
- `tehas host-message set <id> --level info|warn|alert --text TEXT [--link URL]`, `clear <id>` and `list [--json]` keep up to 20 short messages for a factory in `state/host-messages.json`, and `tehas api` lists the feature `host-message` (#1873).
- The MCP server masks the same values as the host: the secret settings and the literal model keys of `models.json`, wherever they stand in a log. The server gets salted sums of them, not the values.
- The pinned Node moves from 22.23.4 to 22.23.5.
- The pinned gh moves from 2.103.3 to 2.104.0.
- The pinned Rust moves from 1.99.1 to 1.100.0.
- `tehasbot refresh --pr N` asks for the refresh of one pull request at once, whatever `TEHAS_REFRESH_CONFLICTS` and `TEHAS_REFRESH_EVERY` say. It applies the timed run's rule, writes the request with `"asked": "pr"`, and exits 3 when the pull request is not one the factory refreshes or does not conflict. `tehas api` lists the feature `refresh-pr` (#1874).
- The messages of `tehas host-message` show in the health file as `checks.hostMessages`, in `tehas status`, in the MCP `factory_status` answer and in the front pages' banner. An `alert` or `warn` message makes the factory warn with its text, and `tehas api` lists the feature `host-message-health` (#1875).
- With `TEHAS_REFRESH_CONFLICTS` other than 1 the dispatcher starts a refresh that `tehasbot refresh --pr N` asked for (`"asked": "pr"`), in a cycle slot, and counts it in the demand of `tehas status`. A request without `"asked"` still waits, and `refreshHold` names the setting only while such a request waits. The sandbox image's hold and every other start check are as before. `tehas api` lists the feature `refresh-pr-starts` (#1876).
- Attachment links are taken only from GitHub's attachment folders. A part of
  a link's path that is `.` or `..`, or holds an escaped `.`, `/` or `\`, ends
  the link there, curl asks for the path as written, and the bot's token goes
  only with a whole attachment link. This holds for the images and files a
  cycle is given and for the Protolab's files.
- The improvement loop's analyst is given the body of an issue only when the
  issue carries `tehas:improvement` or is of the improvement type. Of any other
  issue it is given the title and labels, and the Cycles lines of its body are
  no longer read.
- MCP answers say which text comes from outside the factory: the handshake's
  instructions and the descriptions of the tools that return issue titles,
  failure causes, park reasons, console, log, event or decision text call it
  third-party text, to be read as data. An issue title is served on one line,
  without control or direction characters, and cut to 200 characters.
- Only the factory's own pull requests hold an issue. An open pull request takes `tehas:ready` off an issue it closes only when its branch is in the product repository and the bot or an account in `TEHAS_ALLOWED_LABELERS` opened it. A pull request from a fork, or by any other account, holds nothing.
- A planning turn carries only files inside its tree from one turn to the next: no part of the session's path is followed through a link, special files are left out, and one carry takes at most 1024 files and 32 MB.
- A preview's build runs with no network and in `tehas.slice`, under the slice's memory limit. A `FROM` image is still pulled; a `RUN` step reaches nothing.
- The release workflow publishes only a tag whose commit is on `main` and that
  an admin of the repository pushed. A tag on any other commit, or one pushed by
  a bot or an account without admin rights, publishes nothing.
- An edit in the second of an approval ends it. GitHub's times count whole
  seconds, so an edit or rename of an issue by another account in the second
  `tehas:ready` was applied, or a retry was ticked, now counts as after it, and
  the issue waits until it is approved again. The approver's own change in that
  second is still the text it approved.
- The scratch cap counts every file a cycle writes: a scratch under `TEHAS_SCRATCH_DIR` with more than 500,000 files and directories counts as over `TEHAS_SCRATCH_MAX`, and as the largest under `TEHAS_CYCLE_STOP_FREE`, instead of as the part that was read.

### Held back

- Node 26.13.1 is out, a new major version. `host/versions.env` keeps 22.23.5: the move is a person's call.

### Adopter action

- After renaming the factory's GitHub App, run `console ids record` (or `tehas update`) so `state/account-ids` holds the new login; until then the millwright's labels do not count.

- A pull request whose title still starts with `WIP: ` or `HALT: ` keeps it: tehas does not change it again. Take the prefix off by hand before merging if you do not want it in the merge commit. A program that read `pr-title` from `tehas api` should read the issue's labels instead.

Take `TEHAS_PRIORITY_FIELD`, `TEHAS_LOW_GATE` and `TEHAS_LOW_GATE_WAIT` out of `instance.env` and `optional.env` before updating. To keep an issue first, run `tehas order set --issues <n>`. The labels `tehas:urgent` and `tehas:next` order nothing now; delete them from the repository with `gh label delete tehas:urgent` and `gh label delete tehas:next` once no issue needs them.

A `preview/Dockerfile` whose `RUN` steps fetch from the network (a package install, a download) now fails to build. Put what it needs in the commit or in the `FROM` image. To try a recipe by hand, build it with `docker build --network none`.

## v0.28.0 (2026-11-12)

### Changes

- A write from a cycle's container that reads its body from standard input as
  `--body-file=-` is now sent once, like `--body-file -` already was. Before, a
  rate limit made the shim send it a second time after its input was used up,
  so the second write went out with an empty body (#1699).
- A poll that cannot read the bot's pull requests no longer ends. It logs `WARN: the bot's pull requests could not be read, so no cycle is stopped for its pull request this poll` once, stops no cycle for a pull request, and goes on: a running cycle whose issue is closed is still stopped, the rest of the clean-ups run, and the ready queue still starts. Before, one failed `gh pr list --author <bot>` stopped the whole poll with exit 1, so no other clean-up ran and no cycle started.
- A poll that cannot read the pull requests marked `tehas:refreshing` no longer ends. It logs `WARN: the pull requests marked tehas:refreshing could not be read, so no pull request is cleared of tehas:refreshing this poll` once, clears no mark, and goes on: the rest of the clean-ups run and the ready queue still starts. Before, one failed `gh pr list --label tehas:refreshing` stopped the whole poll with exit 1, so nothing else in it ran. (#1701)
- The analytics report credits a merge only to the pi-rukas version of the run that made it. Before, every version whose runs reached a pull request on an issue counted the merge, so an older release was credited with work it did not ship (#1749).
- The Energy use section of the dashboard no longer links a repository of
  tehas's own. The energy file names the mesh software in `source` and links
  nothing unless the host sets `TEHAS_ENERGY_SOURCE_URL` in
  `~/.config/tehas/env` to an `https://` address, which the page then links
  under `DATA SOURCE`. With no such setting the name is plain text. (#1774)
- The `--json` object of `tehas limit` has a JSON Schema in the source,
  `api/limit.schema.json`, and four samples beside it, one for each state, that
  its tests keep in step with what the command prints. A program that reads the
  object can copy the samples into its own tests (#1808).
- The manual names every file the docs server publishes under `/live/`: a new
  section of the factory API page, "Files under live/", holds one row per name,
  with the program that writes it and what reads it. The docs server now answers
  404 under `/live/` for any name that list does not hold, so a file a new
  writer puts under `live/` is not served until the table and the edge's list
  name it alike. This touches what the edge serves. Every name served today is
  in the list and still served; the two health addresses, `/health` and
  `/healthz`, keep reading the health file outside the list as they do today
  (#1809).
- When every blocker of a `tehas:blocked` issue has closed and the issue does not start in that poll, the dispatcher says once in a comment that the hold has cleared and that the label stays on until the start. An issue carrying `tehas:blocked` and `tehas:next` together no longer reads as held (#1860).
- The `--json` object of `tehas freeze` and `tehas thaw` has a JSON Schema in
  the source, `api/freeze.schema.json`, and four samples beside it that its
  tests keep in step with what the commands print: no cycle running, a freeze
  asked of a running cycle, a cycle the watch has paused, and a thaw asked of
  that one. A program that reads the object can copy the samples into its own
  tests (#1863).
- The `--json` object of `tehas history` has a JSON Schema in the source,
  `api/history.schema.json`, and two samples beside it that its tests keep in
  step with what the command prints: `api/history.sample.json`, a listing of
  three cycle ends and a planning turn with the cursor to keep, and
  `api/history.empty.json`, a factory with nothing ended. A program that reads
  the listing can copy the samples into its own tests (#1864).
- The `--json` object of `tehas panel` has a JSON Schema in the source,
  `api/panel.schema.json`, and two samples beside it that its tests keep in
  step with what the command prints: `api/panel.sample.json`, one panel set, and
  `api/panel.empty.json`, a factory with none. The same object is
  `state/panels.json` and the `live/panels.json` the dashboard reads, so a
  program that reads either can copy the samples into its own tests (#1865).
- `tehas disk --cycles` says what each running cycle writes: for every container the daemon lists under the name a cycle's container has, its issue, the bytes of its writable layer and the bytes of block IO it has written. A figure that could not be read is `null` with the reason, never 0. `tehas api` lists the new feature `cycle-writes` (#1872).
- A program that crashes during `scripts/test.sh` leaves no core file in the
  checkout. Every task of the run starts at the core limit of 0, which its
  test file and everything that file starts inherit, so the kernel is never
  asked to write a dump where a later check of the tree would read one. At the
  end of the run the checkout is read for the files the limit meant to prevent,
  so a host where the limit did not take effect fails the run instead of
  passing, and only `core` and `core.<pid>` are taken for a dump: `core.txt` is
  a file a test meant to write. `TEHAS_TEST_CORES` set to anything keeps the
  dumps and names them, which is how a person sees what a crash really leaves,
  and `TEHAS_TEST_CORE_PATTERN` stands in for the host's
  `/proc/sys/kernel/core_pattern` for such a run. A host with no `prlimit` is
  told so once and the run stops, as it is for a missing cargo. A factory's
  final verify failed on dozens of `core.<pid>` files its workspace root had
  collected this way (#1887).
- `tehas drain --json` has a published contract: `api/drain.schema.json` in the source says what the object holds and `api/drain.sample.json` and `api/drain.running.json` are samples of it, made by the command. The drain section of the manual names its fields. Nothing the command prints has changed (#1894).

### Adopter action

To keep a link under `DATA SOURCE`, set `TEHAS_ENERGY_SOURCE_URL` in
`~/.config/tehas/env` to the address of the mesh's project and restart
`tehas-energy.service`. Nothing to do to lose it: the old link was one
repository named in the platform, and it is gone for every host.

## v0.27.0 (2026-11-11)

### Changes

- The factory acts as one GitHub App, named by `TEHAS_GITHUB_APP_ID` alone. The load refuses an instance without it. The app's login is read from `state/github/login` and given to `TEHAS_BOT_LOGIN` and `TEHAS_MILLWRIGHT_LOGIN`, so the millwright may be the bot itself.
- `TEHAS_GITHUB_APP_INSTALLATION`, `TEHAS_BOT_LOGIN` and `TEHAS_MILLWRIGHT_LOGIN` in `instance.env` each print a warning and are ignored once the login file exists.
- `GH_TOKEN` in `~/.config/tehas/env`, `GH_CYCLE_TOKEN` and `TEHAS_CYCLE_LOGIN` are refused with exit 78. A cycle's pull requests are the app's own, so the host no longer counts a second account as the factory's.
- A cycle's `gh issue create`, `gh issue edit` and `gh issue comment` go through the host, which runs them with the app's token and refuses labels, assignees, state, another repository and any `<!-- tehas:` marker. A cycle comments only on its own issue and on issues it created, edits only issues it created, and has at most 50 such writes. The cycle's own token reads issues only.
- `tehas setup --new-app` makes the factory's GitHub App from a manifest: it prints one link for your browser, takes back the address GitHub opens, and writes the app's key and `TEHAS_GITHUB_APP_ID`. `tehas setup --app-id <id> --app-key-file <key>` takes an app you have. `--token-file` is refused; `--app-installation` is ignored, as the installation is looked up. Setup no longer writes `TEHAS_GITHUB_APP_INSTALLATION` or `TEHAS_BOT_LOGIN`, and ends with `tehasbot github-token --check`.
- A machine user's token is no longer a way to run a factory. Each refusal prints `<NAME> is no longer used: the factory acts as a GitHub App. Run tehas setup --new-app or give --app-id and --app-key-file.`
- `install.sh` keeps `libexec/github-token` while a cycle that started before the update runs, so that cycle can still renew its token, and removes it at the next run with no cycle. A new cycle renews its token with `tehasbot github-token`. The next release drops this.
- `install.sh` and `tehas update` show a setting that is no longer used as a warning and go on; a refused setting still stops them.
- A planning turn and a dev session renew their narrowed token every 5 minutes while they run (`tehasbot github-token --session`), so a session longer than an hour keeps GitHub.
- A comment of the millwright's counts as its answer to a planning question only when its first line is `<!-- tehas:millwright issue=<n> action=answer -->`. The millwright is the bot, so the host's own notes are its comments too, and they no longer count as replies.
- The narrowed token of a container has Contents and Pull requests write, Issues read and Metadata read. GitHub lets Pull requests write rename the repository's labels, so each granting `tehas:` label is pinned to its GitHub id in `state/labels`: `tehas labels` pins the labels it makes, a host from before the pins is pinned by its first poll, and after that the poll pins nothing. An application of a label with another id, or of a granting label with no pin, grants nothing and is logged.
- Once the app's login is known (the first token minted after the update), the millwright is the app. A separate millwright account loses its rights from then on: its `tehas:ready` is taken off as an unauthorised label, and its marked comments carry no grant.
- The manual's GitHub App page starts with `tehas setup --new-app`, and the pages on the host, the millwright and bootstrap describe one app for everything the factory does.
- A Retry ticked in a park comment is no longer lost when `tehas:question` is taken off and `tehas:ready` applied by hand: the tick lifts the park's hold, and the issue starts on the next poll (#1829).
- The state store moves to schema 11 and drops eighteen tables that nothing wrote or read, such as `pause_flag`, `limits` and `health_samples`. The pause, the limit and refresh requests were always kept in files under `state/`. `store check` now counts 23 tables (#1770).

### Adopter action

Set `TEHAS_GITHUB_APP_ID` in `instance.env` (`tehas setup --new-app` makes the app), take `GH_TOKEN` and `GH_CYCLE_TOKEN` out of `~/.config/tehas/env`, and take `TEHAS_CYCLE_LOGIN` out of the settings. Take `TEHAS_GITHUB_APP_INSTALLATION`, `TEHAS_BOT_LOGIN` and `TEHAS_MILLWRIGHT_LOGIN` out too, to stop their warnings.

There is nothing to configure for the millwright: the app is the millwright. Whatever acted as a separate millwright account must act as the app from the update on.

If you delete and recreate a `tehas:` label, remove its line from `~/tehas/state/labels`, delete the label, and run `tehas labels` to make and pin it.

None beyond `tehas update`. The store's migrate compacts the file after the drop, so it rewrites `state/tehas.db` once; the backup under `state/backup/` is taken before, as on every update.

## v0.26.0 (2026-11-11)

### Changes

- The pinned ctx7 moves from 0.8.2 to 0.10.0.
- `tehas update` builds the dispatcher again when the refresh help text changes. The text now lives with the dispatcher, so it counts in the source sum that decides what is due (#1694).
- A poll that cannot read the issues carrying `tehas:question` no longer ends. It logs `WARN: the issues with a question could not be read, so no question is answered this poll` once, answers no question and starts no retry, and goes on to open a planning session and start the ready queue as it does when that list is empty. Before, one failed `gh issue list` for that label stopped the whole poll with exit 1, so no cycle started either.
- CI checks the locked dependencies against published advisories: the gate downloads OSV-Scanner at the version `host/versions.env` pins, checks it against the checksum that release publishes, and fails on a known advisory in `console/Cargo.lock` or the npm lockfiles under `host/npm/` and `host/sandbox/npm/`. An advisory carried on purpose is recorded in `osv-scanner.toml` with its id, its reason and the date to look again, after which the gate fails on it until it is fixed or the date moves with a new reason (#1784).
- `install.sh --check` no longer reports `Sandbox: BEHIND` for an image built after the last status run. It read the health file, which still named the image before, so an update that rebuilt the image on a new pi-rukas release stopped at its own check until the next poll. When the image's `tehas.rukas` label is not the image the health read, the line is `Sandbox: NOT READ` and is not a finding.

### Adopter action

None.

## v0.25.7 (2026-11-10)

### Changes

- The manual links the factory floor at `/floor` on every page that names it. With the default design the floor is not at `/`, so those links sent a reader or an agent to the business page (#1696).
- The business front page shows token use in its Performance section when the factory's host sends `tokens` in `/host/bridge.json`: a table by day and one by model. `tehas api` lists the feature `host-bridge-tokens` (#1797).
- With a GitHub App, a cycle no longer needs a user account. Its container gets a second token from the app, for the product repository only, with Contents, Pull requests and Issues write, renewed while the cycle runs. Pull requests and comments from a cycle carry the app's `<slug>[bot]` login. `GH_CYCLE_TOKEN` and `TEHAS_CYCLE_LOGIN` are no longer needed with an app (#1814).
- The pinned Playwright moves from 1.64.1 to 1.65.0.

### Adopter action

With a GitHub App: nothing is required. A `GH_CYCLE_TOKEN` in `~/.config/tehas/env` is no longer used; remove it and revoke the token on GitHub. You can remove `TEHAS_CYCLE_LOGIN` from `instance.env` once no open pull request of that account is left for the factory to follow. `tehasbot github-token --cycle --check` shows that the app can make the cycle's token.

## v0.25.6 (2026-11-09)

### Changes

- `analytics.db` reads the pi-rukas result of schema 5 again. Since the result moved to schema 5, a run's usage, roles and pi-rukas version from the result were left empty (#1793).
- `analytics.db` keeps each run's tool calls and failed tool calls, in total and per role, and the driver the result says ran it (`result_driver`) beside the one the approval bound. They need pi-rukas v0.14.66 or later and are NULL before it. Analytics schema 4; a file at schema 2 or 3 is migrated in place (#1793).
- The host bridge can add up to four items to the front pages' menu, each
  opening its page in the dock as a panel does. Without a host the menu is as
  it was.

### Adopter action

A program that pins the analytics schema at 3 moves its pin to 4 before it reads a copy from this release: the export's `schema` is 4.

## v0.25.5 (2026-11-08)

### Changes

- The dashboard reads `/host/bridge.json` on its own origin, where a host that fronts the factory's domain can give a link for tickets, notices at the top of the front pages and short notes on tickets. tehas answers 404 under `/host/` itself, so a factory without such a host is unchanged. The dashboard pages unregister any service worker on their origin. `tehas api` lists the feature `host-bridge`. The contract is in the API page, "The host bridge".

### Adopter action

None.

## v0.25.4 (2026-11-08)

### Changes

- A cycle whose push or pull request failed on GitHub's side (a 5xx, a 429, a rate limit, a timeout or a connection error) is finished by a later poll with the same `tehas-cycle finish` that `tehas:finish` runs: at most 3 tries, at least 10 minutes apart, within an hour. A 4xx that is the request's own, a failed test, a review or a park still waits for the ask. The cycle's record says which end step failed and whose fault it was, and `tehas status` lists a cycle waiting to be finished (#1726).
- A refresh whose pull request conflicts with the branch no longer runs a cycle that cannot finish. pi-rukas up to v0.14.58 stops every such refresh on `consolidated-verify-conflict`: its develop step puts the pull request's own commits back onto the branch and they conflict again. On an image whose `--capabilities` does not set `features.continuePrMergeVerify`, `tehas work` asks git first whether the merge conflicts, starts no container when it does, and parks the issue as a stopped refresh, reason `refresh-conflict`, naming the conflicting files. A clean merge runs the refresh as before (#1727).
- `install.sh --check` no longer reports `Sandbox: BEHIND` for a sandbox image built from a pi-rukas release that came out after the host last asked upstream for its target: the status run asks again as soon as the image moves off the target it keeps, and an image on a later release of the line followed is ahead, not behind (#1732).
- `bootstrap.sh user` no longer builds the sandbox image with the `build.sh` of an installed tehas of another release. On a machine with an older install, as a factory whose first setup never finished, it ran that release's build, which refused the tools just installed (`sandbox: vipune is 0.20.3, versions.env names 0.15.0`), and the install stopped. It now says the installed tehas is another release and leaves the build to `install.sh` (#1743).
- `tehas freeze <issue>` and `tehas thaw <issue>` hold one running cycle still without ending it, and let it go on. The watch pauses the container. While it is frozen, neither the stall nor the time limit counts, and on the thaw the cycle has the time it had left. A program that watches the host disk can hold the cycle that writes most instead of stopping it. `tehas api` lists the feature `freeze` (#1745).
- A running refresh keeps `tehas:refreshing` when `TEHAS_BOT_LOGIN` is set without `[bot]`. Before, every poll took it off (#1752).
- Health no longer warns that the slots object is not the shape when a hold text holds a quote (#1753).
- The shell test runner (`scripts/test.sh`) is stricter. A test file that exits 0 without the count line of `t_done` fails, named `ended before t_done`, so a stray `exit 0` no longer passes the cases after it. A missing shellcheck fails the run in CI or with `TEHAS_TEST_STRICT` set; elsewhere it is still skipped, now as a `SKIPPED:` line in column 1. A file with skipped cases now counts toward the case total (#1760).
- `tehas-cycle finish` rebases in a repository of its own beside the kept workspace and pushes to the instance's repository on GitHub; it runs no git command in the workspace.
- The read-only status reads a workspace's pull request file only when it is a plain file.

### Adopter action

A factory upgrade that stopped at `Sandbox: BEHIND` right after a pi-rukas release: after updating, run the check again (`install.sh --check`, or the factory's own check) once a status run has passed.

## v0.25.3 (2026-11-07)

### Changes

- The pinned ctx7 moves from 0.8.2 to 0.9.0.
- A release is gated on the speed lane: `.github/workflows/release-gate.yml` runs the whole gate on one commit on a `[self-hosted, speedlane]` runner and builds the sandbox base image and the sandbox image with `host/sandbox/build.sh`, with a smoke run of vipune in it. `scripts/tag-release.sh` tags a commit once a run of it on that exact commit is green, starting one and waiting for it when there is none, and runs no gate of its own then; `--local-gate` runs the gate on the machine as before, and `--no-verify` runs none. A batch pull request titled `Express Lane ...` runs `verify` on the speed lane too (#1718).
- `install.sh --check` no longer calls drift what Pi 1.5.0 writes itself: a `~/.pi/agent/settings.json` that differs from the installed one only in the `defaultProvider` and `defaultModel` Pi set when a person picked a model, or in Pi's key order, passes. A key tehas sets that differs is still drift. `~/.pi/agent/mcp.json` is installed at mode 600. The generic Pi settings put `httpIdleTimeoutMs` at the top level, where Pi 1.5 reads it (Pi 1.5 ignored it under `retry.provider`); an instance `settings.json` with it nested has it moved there at install, and the cycle's `provider retry:` log line reads either place (#1723).

### Held back

- Node 26.13.0 is out, a new major version. `host/versions.env` keeps 22.23.4: the move is a person's call.

### Adopter action

A factory whose upgrade to v0.25.2 stopped at `install.sh --check` with `differs: ~/.pi/agent/settings.json` or `mode: ~/.pi/agent/mcp.json is 600, wants 644` (seen on koala's tehas-lab) passes the check after `tehas update` to v0.25.3: the update installs the new settings.json and sets mcp.json to 600. An instance with its own `settings.json` can move `httpIdleTimeoutMs` out of `retry.provider` to the top level itself; install does it either way.

## v0.25.2 (2026-11-07)

### Changes

- A first `tehas setup` on a new factory with a GitHub App no longer stops at `console ids record` with "gh exited 4". With no `GH_TOKEN`, the step makes the app's installation token from its key, as `tehasbot github-token` does, and stops with 78 when no token can be made (#1714).
- The sandbox base builds again: vipune and oo are built on Ubuntu 24.04, the distro of the image they run in, not on Debian bookworm, whose glibc 2.36 could not link the onnxruntime that vipune's embeddings download. On v0.25.1 `tehas update` stopped at the sandbox step with `undefined symbol: __isoc23_strtol`. The base build now also runs vipune and oo, so a binary that does not start stops the build (#1716).

### Adopter action

A factory that stopped on v0.25.1 at the sandbox step (`update: ... follow-up(s) are not done, recorded in .../state/update-pending`) runs `tehas update` again after updating to this release; it runs the pending follow-ups, `sandbox` among them, and `update-pending` empties. A factory that did not stop has nothing to do.

## v0.25.1 (2026-11-07)

### Changes

- A cycle whose pull request is merged, but whose runner was stopped mid-step (a lens-fix fixer killed by the end of the cycle, say), is now recorded as `merged` with exit status 0, not with the runner's exit. The runner's own exit is still kept and named in the issue comment (#673).
- A cycle's record for the improvement loop keeps the whole reason it ended with, up to 2000 characters, where it was cut at 200 mid-word; a longer one ends ` (cut)`. Its new `handoffDelivered` says whether pi-rukas's handoff reached a comment on the issue or its pull request (`null` with no handoff), and a handoff that reached none is a `WARN` line in the cycle's log (#718).
- With `TEHAS_OVERLAP_HOLD=1` the dispatcher holds a start while a running cycle's branch changes a path the issue's body names, and logs `wait #N: a running cycle on #M changes <path>`. Off by default (#725).
- Troubleshooting has an entry for the `verify-baseline-red` park: what it means, how to find the red case when pi-rukas names no assertion, and `TEHAS_BRANCH_CHECK`, which holds new cycles while the branch is red instead (#751).
- A cycle pi-rukas ended at a child's run bound (`child-timeout:<step>`) is on the improvement loop's record with the status `child-bound`, not `aborted`, so it is not read as an abort (#752).
- The manual says how `TEHAS_VERIFY_TIMEOUT`, the gate's wall time on a loaded host and `TEHAS_TICKET_CONCURRENCY` have to agree, how to read the gate's longest runs from `analytics.db`, and what this repository's own gate takes under load (#803).
- A cycle's `manifest.json` says in `linksUnavailable` why it lists no image: the text links no file, or the instance gives a cycle none. It is null when every link is listed (#822).
- A drafted plan whose title only names the issue it plans (`feat: Plan issue #608`) is refused like `EPIC: EPIC`: Update this issue keeps the person's title and body and the comment says why (#1015).
- The sandbox image is built from a lean base that `sandbox/build.sh` makes on the host from the pi-rukas clone at the commit followed (`sandbox/base.Dockerfile`), instead of upstream's devcontainer image. The user is made at the tehas user's uid in the first layer, so the remap no longer stores every file twice, and Playwright brings only its headless shell. The image went from 11.5G to 5.6G on nessie and 3.8G in a local build of v0.14.54 (#1548).
- A host keeps the sandbox images of two builds, the current one and the one before it, whatever their age; `tehasbot clean` no longer waits for `TEHAS_CLEAN_AFTER` to take older ones (#1548).
- A directory that holds cargo's `CACHEDIR.TAG` is build output whatever its name, at a cycle's end and in `tehasbot clean` (#1548).
- What a closed issue left on the host goes at the next poll; an open issue's kept workspace waits `TEHAS_WORKSPACE_KEEP_DAYS` days, 7 by default. The tree a retry moved aside goes when that retry ends (#1548).
- A pull request adds its changelog lines in `changelog.d/<issue>.md`, with `### Changes` and `### Adopter action`, instead of editing `CHANGELOG.md`, so two open pull requests no longer conflict there. With no issue the file is named after the branch, each `/` a `-` (`scripts/collect-changelog.sh --name <branch>` prints it). `scripts/release-notes.sh Unreleased` shows the fragments' lines in the Unreleased section, ordered by issue number. `scripts/tag-release.sh` counts their Adopter action, shows the collected section with `--dry-run`, and before it tags has the head's own `scripts/collect-changelog.sh` move them into the release's section in a pull request from `changelog-<tag>`. A tagged release's notes are unchanged (#1606).
- A factory run by tehas-industry shows the industry's alerts about it: paused too long, frozen, or held still by one ticket. `tehasbot health` reads `state/industry/alerts.json` into `checks.industry.alerts` and warns with the first alert's text, so `tehas status` and the MCP `factory_status` say it, and the factory floor and the plain dashboard show a banner at the top while an alert is current (#1642).
- The status tests expect the sandbox image of the user who runs them, so `tehas setup`'s product check passes on a factory that builds tehas under a user other than uid 1000 (#1644).
- `host/sandbox/build.sh` no longer refuses every instance `sandbox.Dockerfile` as "not built on" the image of the run: it now reads the image layers one id per line, where it read Docker's one bracketed line as a single layer (#1653).
- The factory finishes a stopped cycle when the issue asks: a comment that starts with `<!-- tehas:millwright issue=<n> action=finish -->` and gives the reason, then the new label `tehas:finish`, from an allowed labeller or from the millwright within its grant. The poll takes the label off, runs `tehas-cycle finish`, and comments with the draft pull request's URL or the one line of why not. `tehas api` lists the feature `finish`, and `factory_decisions` answers each ask taken as the decision `finish`. `tehas update` creates the label (#1665).
- A new instance setting, `TEHAS_DESIGN`, draws the whole site in one design: `beesknees26`, the default, or `pixel`. With no setting every page is beesknees26, `/` included, with the beesknees26 logo and share card, and `/` is the business page. `TEHAS_DESIGN=pixel` draws every page in pixel, the manual, `/business`, `/dashboard` and the Protolab included, with the animated factory and its share card, and `/` is the factory floor. `/floor` and `/business` are always there in either design. Any other value stops every command with 78 (#1668).
- `TEHAS_THEME=beesknees26` and `TEHAS_LAYOUT=business` now ask for the default and load as no-ops, as an empty value does. `TEHAS_THEME=pixel`, `TEHAS_LAYOUT=floor` and every other value of the two retired settings stop every command with 78 and say to use `TEHAS_DESIGN` (#1668).
- The pinned Pi moves from 1.4.0 to 1.5.0.
- The pinned rustup moves from 1.29.2 to 1.29.3.
- The pinned vipune moves from 0.15.0 to 0.20.3.
- The pinned oo moves from 0.5.0 to 0.10.1.
- The pinned Caddy moves from 2.11.7 to 2.11.9.
- A new setting, `TEHAS_ISSUE_TYPES`, lets the organisation's issue types mark the kinds `improvement` and `prototype` in place of the `tehas:improvement` and `tehas:prototype` labels. The improvement loop files its issues with the type, the dispatcher holds an issue of the type as it holds one with the label, and the Protolab lists the issues of the type set by an allowed account. A type the organisation does not have stops each with 78. Unset, the labels work as before (#813).
- `tehas status --json` has a `versions` key: the tehas release the host runs against the newest one, and the pi-rukas version the sandbox image runs against the one the host follows, each with `behind`, read from the health file and `null` where it cannot be read. `tehas api` names the feature `status-versions` (#1680).
- `TEHAS_EGRESS=1` limits where a cycle, a planning turn, a review and a `tehas dev` session can connect: they go on an internal Docker network whose one way out is a proxy that allows only GitHub, the npm and crates.io registries, the endpoints in models.json and the hosts of `TEHAS_EGRESS_HOSTS`. Off by default (#417).
- The host's gh shim sends a write that GitHub refused for a rate limit once more after a minute, and only that call, unless it was typed at a terminal, as the container's shim does. `tehasbot github-writes` shows the GitHub writes of the last day by hour, with the busiest minute, against GitHub's limits (#649).
- A cycle's container, every agent in it and the push check before it, is given the cycle token `GH_CYCLE_TOKEN` from `~/.config/tehas/env` as its `GH_TOKEN`, never the host's own token or the GitHub App's. The app's token directory is no longer mounted into a cycle. Without `GH_CYCLE_TOKEN`, `tehas work` exits 78 before it calls GitHub, Docker or git (#746, part of #51).
- `TEHAS_CYCLE_LOGIN` in `instance.env` names the account of the cycle token. The host counts it as the factory's own beside `TEHAS_BOT_LOGIN`: the cycle's report finds the cycle's pull request by it, the poll stops a cycle whose pull request is merged or closed, the refresh refreshes its conflicted pull requests, a comments retry reads its pull requests and leaves out its comments, and `console pr-title` keeps its titles. With a GitHub App, `tehas work` exits 78 without it. The load refuses it in `TEHAS_ALLOWED_LABELERS`, or as `TEHAS_MILLWRIGHT_LOGIN`.
- A GitHub read that fails on a bad minute (a 5xx, a bare 403, or its time bound) is tried once more in `tehasbot status` and `tehas tidy` too, as in the poll, and the poll now waits its second before the retry rather than after it (#823).
- `tehasbot status` and `tehas tidy` name gh's error in their WARN lines, and `tehasbot status` writes its snapshot when a read fails: the part that read fed is kept from the file before and named in `stale`, so the pause, all-hands and the rest stay current (#823).
- Health counts the GitHub calls that failed in the last ten minutes (`checks.github`) and warns from three; `tehas status` prints a `github` line with the count and the last error (#823).
- `TEHAS_READ_ONLY=1` makes an instance that writes nothing to GitHub. It reads issues and code and runs cycles as usual. Every write of the host's `gh` and of a cycle's container is refused and said as `read-only: would ...`, a cycle's branch stays in its workspace with the pull request it would have opened, and the dispatcher keeps its starts in `state/read-only` instead of the labels. `tehas status --json` says `"readOnly": true` and the dashboard lists the results. Off by default (#608).
- `tehas state copy --to <file> [--json]` writes a copy of the state store as it is at one moment to a new file, without stopping a running cycle, and says the copy's schema (the number `tehas state check` reports), its rows and the time it took. It refuses a name that is taken, a directory that is not there and one under `live/`, in one line, and writes nothing else. `--json` prints the object of `api/state-copy.schema.json`, and `tehas api` lists the feature `store-copy` (#1707).
- `tehas state load --from <file> [--json]` fills a drained factory's new or empty state store from a copy made by `tehas state copy`, the inverse of the copy, to restore a factory on a new host. It refuses, in one line and with the store as it was, a factory that is not drained or runs a cycle, a store that holds history, a copy that is not there or does not pass its integrity check, and a copy of a newer schema, naming both numbers; a copy of an older schema is brought forward as an update would. The rows are loaded in one transaction. `--json` prints the object of `api/state-load.schema.json`, and `tehas api` lists the feature `state-load` (#1710).

### Held back

- Node 26.13.0 is out, a new major version. `host/versions.env` keeps 22.23.4: the move is a person's call.

### Adopter action

Run the query in "The gate's bound and the cycles at once" on the operating page. When the longest run of the gate at the cycles you run is near `TEHAS_VERIFY_TIMEOUT` or above it, raise the bound or lower `TEHAS_TICKET_CONCURRENCY`, and write the measurement beside the number in `instance.env`.

The next `tehas update` builds the base on the host, which needs the pi-rukas clone in `~/tehas/repos/pi-rukas` that `bootstrap.sh user` keeps, and network for the base's downloads. The upstream `ghcr.io/.../pi-rukas:sha-*` images the host pulled before go with `tehasbot clean` once they are `TEHAS_CLEAN_AFTER` old; other images outside the rule, such as a `pi-rukas:latest`, are removed by hand. Set `TEHAS_WORKSPACE_KEEP_DAYS` in `instance.env` to keep stopped workspaces for fewer or more days.

tehas.app keeps the pixel design with one line that tehas-settings adds to `hosts/tehas-tehas/instance.env`: `TEHAS_DESIGN=pixel`. The docs server reads it when its container is created: add the line before the update, or run `docker compose -f ~/tehas/edge/docs.compose.yaml up -d --force-recreate` after adding it. The Protolab's pages are drawn again at its next pass. Other hosts need nothing: they get beesknees26 everywhere, `/` included. A host that still has `TEHAS_THEME=pixel` or `TEHAS_LAYOUT=floor` takes the line out, and sets `TEHAS_DESIGN=pixel` if it wants the pixel design.

To turn it on, set `TEHAS_EGRESS=1` in `instance.env` after `install.sh`, and add the hosts the product's gate fetches from beyond GitHub, npm and crates.io to `TEHAS_EGRESS_HOSTS`. `docker logs tehas-egress` names every host it refused. It needs Docker 27.1 or later: an older Docker stops the container with 78.

Before you update, make a fine-grained token for the bot account, for the product repository only: Contents, Pull requests and Issues read and write, Metadata read, nothing else. Put it in `~/.config/tehas/env` as `GH_CYCLE_TOKEN=...`. A host updated without it starts no cycle until it is there. Commits, pull requests and comments made from inside a cycle then carry the bot account's name, not the app's. With a GitHub App, also put `TEHAS_CYCLE_LOGIN=<that account's login>` in `instance.env`, or no cycle starts.

Nothing for an instance that does not set it. To run one read-only, run `install.sh` first so the sandbox image has the `gh` that refuses writes, then set `TEHAS_READ_ONLY=1` in `instance.env`.

## v0.25.0 (2026-11-06)

### Changes

- `lib/config.sh` keeps what a login shell, `install.sh` and an update need: `tehas_load`, `tehas_instance_dir` and `tehas_require_instance_settings`, which now asks the console (`console settings require`). `tehas_require` and `tehas_models` are gone; `install.sh` asks `console models used` for the models the agents use (#1590).
- `tehas status --json` says where each running cycle's step is: `stepNumber`, `stepTotal`, `round`, `roundLimit` and `stepSince` on each item of `running`, each left out when not known (#1579). The round is counted from the step's `step-started` lines when the driver gives none; the number, the count and the limit appear once the driver puts them on those lines. A line of `tehas history --json` carries `stepNumber`, `stepTotal` and `round` of the step the cycle ended in, and `prototypes` lists the issues with a Protolab page and when each was built. The state store is at schema 10: `store migrate`, which `install.sh` runs, adds the columns.
- `tehasbot cycle`, `tehas work` and `tehas index` have no script of their own: the console loads the settings and execs `tehas-cycle`, which takes the lock (`state/cycles/<issue>.lock`, `state/index.lock`) and hands it down to the programs it starts, the docker client among them, with rustix's safe `fcntl_setfd` (#1587, #1588). The waits and exit statuses are as before: a second cycle of an issue waits 5 seconds and exits 3, a second `tehas work` exits 5, a second index run exits 3. The dispatcher starts the index as `bin/tehas index --before-cycle`. `install.sh` removes `libexec/cycle`, `libexec/work` and `libexec/index`.
- `tehas dispatch`, `plan`, `dev`, `check-product` and `tehasbot dispatch`, `review`, `improve`, `github-token` go from `bin/tehas` and `bin/tehasbot` straight to the console. Their seven scripts in `libexec/` are gone and `install.sh` removes them; `libexec/github-token` stays until no cycle that started before the update runs, since such a cycle renews its token through it. The gh shim, the poll and a cycle's token renewer run `bin/tehasbot github-token`, and a planning turn runs `bin/tehas plan` from its copy of the code. `libexec/dev-login` stays: the sudo rule of `bootstrap.sh dev` names that one file (#1586).
- `install.sh` asks the console for the checksum of each program's source (`console update sources`), read from the workspace's members and what each takes by path, in place of seven `find | sha256sum` blocks with their own filters (#1592). The attachment checker is now built again when `console/core/` changes, which it links. The first install after this builds each program once, since `tests/` and `src/tests.rs` of every crate are now left out of its source.
- `install.sh` asks the console what is wrong with the instance (`console update findings`) in place of its own stat and jq checks (#1592): settings another account can write, the load and the settings an instance has to set, and `models.json` against the models the agents and the product's session use, with the console's own rule for the keys. The findings and their words are as before; a `providers` that is not a map of provider names is now one too, as it already was for `console models keys-ok`.
- `install.sh` asks the console for Pi's `settings.json` and `models.json` (`console update pi`) in place of two jq programs (#1592). The defaults and what an instance gives are as before. The keys are now written in sorted order, so the first install after this copies both files once; Pi reads them the same. A model list or settings file that is JSON but not shaped as Pi reads it (a provider or model that is not an object) is named as such rather than as not valid JSON.
- `install.sh` asks the console for the rest (#1592): the files an older tehas installed and this one removes are a data file, `console/src/update/retired.list` (`console update retired`), in place of a list in the script; the `--check` report is `console update report`, and the notes a real run ends with for the slice and the sandbox image are `console update notes`, in place of `slice_state`, `images_say` and two jq programs. The lines and the exit status are as before. A `state/check-product.json` with no `failures` list is now one `Product: NOT READ` line, where it was a line made from it and then that one.
- What a release packs is the plain list `lib/release.list` (sections `[dirs]`, `[plain]`, `[extra]`), read by `scripts/pack-release.sh`, in place of the bash library `lib/release.sh`. `install.sh` installs the list and removes an installed `lib/release.sh` (#1585).
- The health file has `checks.rukas`: the pi-rukas commit the sandbox image runs (its `tehas.rukas` label) and its version, the commit the host follows and its release, the commit of the host's pi-rukas clone, and `behind` (#1534). An image behind the commit followed makes the health `warn`, and `install.sh --check` says `Sandbox: BEHIND`. `bootstrap.sh user` on an installed host ends with `sandbox/build.sh --if-moved`, so moving the clone moves the image. Before, a host on `PI_RUKAS_FOLLOW=release:0` could move its clone to a new release while cycles kept the old image, and nothing said so.
- The health file has `checks.industry` when the factory is run by tehas-industry, from `TEHAS_INDUSTRY_VERSION` in `~/.config/tehas/env`. A factory without it, or with a value that is no version, has no block and is decided as before. The MCP `factory_status` answer carries `rukas` and `industry` too.
- The footers of the two front pages read their versions from the health file (`tehas v0.24.6 · pi-rukas v0.14.54 · industry v0.9.0`), not from `fun/version.txt` and `fun/rukas-version.txt`. The image build no longer writes `rukas-version.txt`.
- `tehas state check [--json]` prints the state store's schema, integrity check and rows of each table, with `--json` the store's own object, and `tehas api` lists the feature `state-check`. A program that moves a factory read it from `~/tehas/libexec/store check`, a path under the home that may change in any release.
- A planning turn no longer offers a drafted plan that the checks of the issue's text refuse (#1553). The comment still shows the plan, and the question names the rule and lists the open points, with only **End this planning session** to tick. Two rules are new: a plan with lines that end in `[context param]` (the request or tehas's briefs echoed back) and a plan whose Acceptance criteria are pi-rukas's placeholder are refused, on the tick of **Update this issue** and for a plan with no open points too. The planner is given the issue's title without its conventional-commit type, so a drafted title no longer reads `chore: chore:`, with the type given as the planner's `--type` (`chore: ...` is planned as a chore, `research: ...` as a spike), and the `criteria` of a request's `pi-spec v1` block as an `ACCEPTANCE CRITERIA:` block, which pi-rukas carries into the draft.
- The retry boxes of a park say what a retry is given: `Retry with the issue and all its comments` and `Retry with the issue text only`, with a line on what each means. A tick of the comments retry records the text of every comment on the issue and on the bot's pull requests for it (conversation comments, review bodies, inline review comments) up to the tick, by an account of `TEHAS_ALLOWED_LABELERS` that may write to the repository then, the bot's own left out; `tehas work` writes them to `comments.json` in the format of trail-openers/pi-rukas#2020 and mounts it even with images and files off. It no longer needs `TEHAS_WORK_COMMENTS`, and `retry-context.md`, which nothing read, is gone. The comments box is offered only when the sandbox image lists `issueComments` or carries the issue-comments polyfill. The old labels still count on comments posted before; they go two releases from now (#1492).
- A start whose approval says driver `lean` (`tehas:lean`) runs `pi-rukas-headless work-lean` instead of being refused, and `tehas work <issue> --driver lean|classic` picks the driver by hand. The image is checked for the `work-lean` flags, `leanHandoffHost`, `leanDeadline` and `workLeanResultSchema` 5; one without them, or a lean restart or refresh, is 78 and parks, and classic never runs in lean's place. `.pi/lean-state/` is excluded in a cycle's workspace.
- The health file has `checks.mcp`: whether the MCP server is on, installed and answers a `POST /mcp` with no key (#1418). A server that is on and does not answer makes the health `warn`, so `/health` tells a stopped MCP server from a factory that is gone.
- An allowed account is its login and its GitHub user id, not the login alone. `install.sh` and `tehas update` record the id of each login of `TEHAS_ALLOWED_LABELERS` and `TEHAS_MILLWRIGHT_LOGIN` in `~/tehas/state/account-ids`, and a label, retry tick, planning answer or comment counts only when its account carries that id. A login that was renamed and registered by someone else authorises nothing. A login that does not resolve, or whose id changed, stops both with 78 and names it; `tehas update --accept-id <login>` records the new id (#1493).
- `bin/tehas` and `bin/tehasbot` are a few lines that run the console, which chooses the command, prints the usage and refuses an unknown one. With no console every command but `tehas setup` stops with 78 and one line, `tehas: no console at <path>: run install.sh`; `tehas top` and `tehas export` ended 1 there before. `tehas index` asks `tehas-cycle` for the checkout and the branch, and `lib/config.sh` loses `tehas_checkout` and `tehas_branch` (#1346).
- Health says when the cleaner's hourly upkeep failed to make a backup: `There is no backup of the state store: the last upkeep failed at <time>: <word>.`, and `checks.upkeep` carries the last upkeep's time, result and the store's word. The cleaner records it in `state/upkeep.json`. Before, health told the reader to wait for the cleaner that was already failing (#1419).
- The dispatcher reads blockers from GitHub's native blocked-by links (#811). An issue with an open blocked-by link is not started, whatever label asks for it, and the log says `wait #N: a blocked-by link holds it`. A link only holds: once every blocker is closed the issue starts under the usual approval rules, so it still needs `tehas:ready` from an allowed labeller. The `<!-- tehas:blocked by=N -->` marked comment keeps working for this release beside the links; a forge answer without the field holds nothing by links. See [Ordering the queue](/operating).
- `TEHAS_PRIORITY_FIELD` (unset) lets an organisation's single-select issue field order the queue in place of `tehas:urgent` and `tehas:next` (#812): `Urgent` counts as `tehas:urgent` when an allowed account made the newest change to the field, and `High` as `tehas:next` when an allowed account or the millwright did. On a repository of a personal account, which has no issue fields, the labels order the queue as before. A field an organisation does not have stops the poll with 78. Unset, the labels order the queue as before.
- The manual: [The forge interface](/forge), what tehas asks of the site its issues live on, as a contract for a second adapter: each term of the trait, its GitHub mapping, and what a forge must offer at minimum (#815).

- The business page's header shows the logo (`/fun/favicon.svg`), as the manual's header does, in place of the old mark it still drew beside the new favicon.
- A new optional setting, `TEHAS_OWNER`: one person's GitHub login. When the dispatcher marks an issue `tehas:running` for a cycle, the same call assigns the issue to that account, so GitHub shows it as taken (#806). An assign GitHub refuses does not fail the claim: the issue is marked running without it and `logs/dispatch.log` says so. A bot's login or more than one login stops every command with 78, and `tehas setup` refuses a login GitHub cannot assign on `TEHAS_REPO`. Unset, nobody is assigned, as before.
- The shell tests use the workspace's build, in `CARGO_TARGET_DIR` or `console/target`, instead of a second one in `console/target/shell`, which `scripts/test.sh` now removes. Each checkout's build is about 170 MB smaller (#1360).
- `scripts/select-tests.sh`, the selection behind `scripts/verify.sh --changed`, is a short exec of `xtask select-tests` in a new workspace crate for development tasks, `console/xtask` (`tehas-xtask`), with its cases as Rust tests. It selects what it selected before; a change under `console/xtask/` asks for the full gate, as a change to the script did (#1595). Nothing in it is installed.
- `scripts/pack-release.sh` is a short exec of `xtask pack-release` (`console/xtask/src/pack.rs`), with its checks as Rust tests. It packs what it packed before, with the same messages and exit statuses; it now needs cargo, which the release runner has, or a build named in `TEHAS_XTASK` (#1595).
- `scripts/tag-release.sh` is a short exec of `xtask tag-release` (`console/xtask/src/tag.rs`), with its decisions as Rust tests: the next version, the remote's head, the changelog's section and its Adopter action, which polyfills upstream still works on, and the pull requests' text. It tags, holds and refuses as before, with the same messages and exit statuses, and still runs git, gh, docker and the head's scripts. It no longer runs `scripts/release-notes.sh` (#1595).
- `scripts/test.sh` is a short exec of `xtask test` (`console/xtask/src/run.rs`), with its decisions as Rust tests: the pool's size, the load wait, the order of the files, the case count, the slowest files and the block of what failed. It runs, prints and exits as before; each check runs as an `xtask test-task` process that records its status. The runner now needs cargo, or a build named in `TEHAS_XTASK` (#1595).

- An open issue whose title starts with an epic marker (`EPIC: ...`, `[Epic] ...`) gets the new `epic` label at each poll. tehas only adds it, and a person's removal is final. The label is for people: sub-issue links still make an epic for the dispatcher and the panel. `live/epics.json` gains `unlinked`, and `tehasbot health` warns about an open issue labelled `epic` with no sub-issues (`checks.epics`).
- An ending never carries a word that says the cycle is still at work. `store
  cycle-end` records `running` or an empty status as `unknown` in `endings` and
  in the heartbeat of that end, and the health page names such a row, from a
  file written before this, as `not an end` instead of listing a finished run as
  a failure that is still running. The two words and their mapping are one set
  in `tehas_core::grammar`, read by both sides (#1417).
- `tehas panel set <id> --label TEXT --url URL` names a page of the project, such as a support chat or a status page, and both front pages show it: an item in the menu opens it in a sandboxed frame in a dock at the side. Up to four, published to `live/panels.json`; `tehas api --json` lists the feature `panels`.

- `scripts/tag-release.sh` moves every pinned tool to the newest minor and patch of its major before it tags: `host/versions.env`, `host/npm/` and `host/sandbox/npm/`, each with its checksum, digest or lockfile, from the tool's own source (`scripts/pins.sh`, `console pins`). When anything moves it opens a pull request on `pins-<tag>` and tags after that is merged; a later major is listed under `### Held back` for a person. A move that fails stops the release; `--no-pins` skips it. The release that makes the move needs cargo, curl, tar and npm where it runs.
- `tehas update` runs in the console from start to end: `console update run` holds `state/update.lock`, runs install.sh with the lock's descriptor (still named by `TEHAS_UPDATE_LOCK_FD`), and has the console install.sh left, or `libexec/console.prev`, finish the run. `libexec/update` only checks that the console answers and execs it. The verbs the script of the release before calls one by one (`update args|wait|gate|prepare|api|finish`) keep working for this release (#1589).

### Adopter action

A park's comment offers the comments retry only on a sandbox image whose
pi-rukas reads the comments blob (trail-openers/pi-rukas#2020) or that carries
the issue-comments polyfill; until then it offers `Retry with the issue text
only` and `Leave it parked`. Nothing to set. A comments retry now asks GitHub
for each author's permission on the repository, which the bot's token already
may read.

None for the pi-rukas and industry blocks: `tehasbot status` writes
`live/rukas.json` at its next run. A `~/tehas/fun/rukas-version.txt` an older
build left can be removed by hand.

To run lean, rebuild the sandbox image on pi-rukas v0.14.47 or later. A
lean start on an older image parks with what the image lacks.

Run `tehas update` (or `./install.sh`) once with GitHub reachable: until the
user ids are recorded, no label, tick, answer or comment of an allowed account
counts, and the poll says so on standard error. If it stops with 78 on a login
whose id changed, check that the account is still the person you mean, then
run `tehas update --accept-id <login>`, or take the login out of the settings.

Name an issue's blockers with GitHub's blocked-by links from now on. The `<!-- tehas:blocked by=N -->` comment still counts in this release and stops counting after it.

To have claimed issues assigned, set `TEHAS_OWNER` in `instance.env` to a person's login with access to the repository. Nothing to do otherwise.

The `epic` label is new in `host/labels.tsv`, so an update runs its `labels`
step; a host that skips it runs `tehas labels` once. Until the label exists,
the poll's write of it fails with a `WARN:` line and nothing else changes.

## v0.24.7 (2026-11-05)

### Changes

- A cycle's scratch has a size limit (#1547). With `TEHAS_SCRATCH_DIR` set, tehas work measures the cycle's scratch every 10 seconds and stops the cycle when it holds more than `TEHAS_SCRATCH_MAX` (20g by default), or when the scratch's file system has less than `TEHAS_CYCLE_STOP_FREE` free (5g by default) and this cycle's scratch is the largest there. The cycle ends `stopped` at the cap `disk`, and its report says which bound it passed. Before, one cycle that copied its container's root into its scratch filled the host's disk and stopped the dispatcher and the other cycles.
- `tehas status`, `tehas status --json` (`held`) and the MCP `factory_status` answer (`held`) name each ready issue the dispatcher holds on its own, with the reason and what clears it: for now, an issue whose last cycle parked and whose body has not changed since (#1437). When every issue in line is held that way and no cycle runs, the health line is a `warn` that names them instead of "Idle, taking work.". Before, a factory whose one ready issue was held reported `pass` and taking work for hours.
- `scripts/verify.sh` checks the workspace's format and lints on every run, not only with `--full`; in CI a missing rustfmt or clippy fails. `tehas setup` runs `--full` on a factory that builds tehas, so unformatted code that passed CI stopped setup three times. `console/dispatch` is formatted again (#1486).
- A cycle that hands off on `lens-fix-reposition` with its pull request open and its review not held waits for a merge (`tehas:awaiting-merge`) instead of parking. The branch already holds the first review round's fix; only the second round's could not be laid on it. It was the most common park from 2026-10-31.
- `console flags pause` takes only `set` and `clear`: `show` and `read`, which nothing called, are gone (#1365). The dashboard's reader of the flag uses the same reading as the health file.
- The console's cycle report reads the stalled and timed stop files once each, so a file whose first word is no count of seconds names neither a stop nor a step (#1207). Before, the two reads of one file could disagree and report a stalled cycle with a step of an unreadable file.
- A factory pull request that waits for a person is titled `HALT: ` instead of `STUCK: `. The next poll renames the open ones.
- `tehas drain` prints its answer when a poll holds its lock for the whole wait: `not drained:`, or `drained: false` with `--json`. It printed nothing, which stopped `industry factory upgrade` with `unreadable factory answer`.
- The libraries no command sources are gone: `lib/attachments.sh`, `cycles.sh`, `labels.sh`, `millwright.sh`, `questions.sh`, `sandbox.sh`, `slice.sh`, `store.sh` and `history-lines.jq`. What still had a caller is in the console or the store now, and `install.sh` removes a host's copies in its stale-file step.
- The host's pinned tools are back to what v0.24.x released: Node 22.23.4, gh 2.103.3, bun 1.4.4, jq 1.8.2, Pi 1.4.0, ctx7 0.8.2, parallel-cli 0.9.4, Playwright 1.64.1, Rust 1.99.1, rustup 1.29.2, codebase-memory-mcp 0.12.1, Caddy 2.11.7 and CI's actions/checkout v7.0.1, each with its checksum, digest or lockfile. A merge had put the earlier pins back in `host/versions.env`, the npm trees beside it, the Caddy digests and the two workflows (#1475).
- The site is two frontends with two pinned looks. The front page (`/`, `/floor`) names `theme-pixel.css` and every other page names `theme-beesknees26.css`, each with its own logo and share card, so no server rewrites a look. `TEHAS_THEME` and `TEHAS_LAYOUT` are retired, the `paper` and `beesknees` themes are gone, the front page is always the factory floor and `/business` is always the business page. The footers no longer link from one frontend to the other (#1488).
- `analytics event --at <t>` keeps the row when the time is a little ahead of the host's clock: within an hour it is stored at now and said on standard error, because the dispatcher passes the time GitHub recorded for the label. Beyond the hour it is still a usage error and no row is written.
- The `sizes` figures count no lead for a ship whose `merged` is stamped before the `ready` behind it, as `refine` already counts it; a negative median lead no longer reaches the report.
- `store prune` also removes the cycle and plan history of an issue whose cycle ended more than its window ago, keeping that issue's last row of each of the two tables, so the state store no longer grows with every issue the factory has ever closed. `store upkeep`, what `tehasbot clean` calls once an hour, prunes with a window of 90 days (`PRUNE_DAYS` in `console/store/src/upkeep.rs`). `tehas history` still answers for a long-closed issue with the line it keeps, and an issue whose cycle ended without a history line of its own keeps all of its rows (#1414).

### Adopter action

`console flags pause show` and `console flags pause read` are gone: a script
which called one of them now gets 64 and the usage. The words of the flag are
what `tehas status` prints, and the object is what `tehasbot status` publishes
in `live/status.json` under `pause.flag`.

A filter, script or search that looks for `STUCK: ` in pull request titles
now looks for `HALT: `.

On a host that sets `TEHAS_SCRATCH_DIR`, a cycle whose scratch holds more
than 20g, or that has the largest scratch when its disk has less than 5g free,
is now stopped at the cap `disk`. Set `TEHAS_SCRATCH_MAX` or
`TEHAS_CYCLE_STOP_FREE` in the instance if a product needs more.

Take `TEHAS_THEME` and `TEHAS_LAYOUT` out of `instance.env`. A line that asks
for what this version does anyway (`TEHAS_THEME=pixel`, `TEHAS_LAYOUT=floor`,
or an empty value) loads and is dropped; any other value stops every tehas
command with 78 and names the line. A host that had `TEHAS_LAYOUT=business`
now has the factory floor at `/` and the business page at `/business`. Run the
two `docker compose ... up -d` lines again: neither server is given those
settings now.

## v0.24.6 (2026-11-04)

### Changes

- A cycle that hands off on `lens-fix-reposition` with its pull request open and its review not held waits for a merge (`tehas:awaiting-merge`) instead of parking. The branch already holds the first review round's fix; only the second round's could not be laid on it. It was the most common park from 2026-10-31 (#1482).
- A cycle's run log past 200 KB is read from its last 200 KB, and the report says what was left out. Such a cycle is parked with its retry boxes rather than handed off, since a log read from its end cannot say nothing came after its last step (#1474).
- A plan that writes over an issue's body keeps the issue's `pi-spec v1` block. A new `tehas:lean` start whose issue has no single valid `pi-spec v1` block starts no cycle: the poll takes `tehas:ready` off and says why once (#1463).

### Adopter action

None. An issue labelled `tehas:lean` needs its `pi-spec v1` block before
`tehas:ready` starts a cycle.

## v0.24.5 (2026-11-03)

### Changes

- `tehas-cycle`'s report reads each stop file of a cycle once, so a file whose first word is no count of seconds can no longer name a stop in one read and a step in another (#1388).
- A test of `tehas-cycle`'s watch waits until the script it wrote can run. On a loaded host it failed now and then, which stopped `tehas setup`'s sandbox gate (#1470). The wider fix is #1471.

### Adopter action

None.

## v0.24.4 (2026-11-03)

### Changes

- `tehas-cycle` writes its standard output as the workspace's other programs do, so `scripts/verify.sh --full` passes its lints again. v0.24.3 failed them, which stopped `tehas setup` at `check-product --sandbox` on a host whose product is tehas.

### Adopter action

None.

## v0.24.3 (2026-11-03)

### Changes

- With `TEHAS_MILLWRIGHT_EPICS=1`, an allowed labeller's `tehas:ready` on an epic approves its open sub-issues for the millwright, which may then plan and start them on that approval (#1465). Off unless set.
- A plan draft that fails the text check changes nothing on the issue (#1394).
- A GitHub read that gives up at its first attempt says why it stopped in the poll's log (#1464).
- The libraries no command sources are gone: `lib/attachments.sh`, `cycles.sh`, `labels.sh`, `millwright.sh`, `questions.sh`, `sandbox.sh`, `slice.sh`, `store.sh` and `history-lines.jq`. What still had a caller is in the console or the store now, and `install.sh` removes a host's copies in its stale-file step (#1400).

### Adopter action

None. To let a person's `tehas:ready` on an epic approve its parts for the
millwright, set `TEHAS_MILLWRIGHT_EPICS=1` (see `instances/example/optional.env`).

v0.24.3 fails `tehas setup` on a host whose product is tehas: use v0.24.4.

## v0.24.2 (2026-11-03)

### Changes

- `tehas drain` prints its answer when a poll holds its lock for the whole wait: `not drained:`, or `drained: false` with `--json`. It printed nothing, which stopped `industry factory upgrade` with `unreadable factory answer` (#1456).

### Adopter action

None.

## v0.24.1 (2026-11-03)

### Changes

- `console flags pause` takes only `set` and `clear`: `show` and `read`, which nothing called, are gone (#1365). The dashboard's reader of the flag uses the same reading as the health file.
- A factory pull request that waits for a person is titled `HALT: ` instead of `STUCK: `. The next poll renames the open ones (#1455).
- `tehas-cycle work` runs a cycle's start, and `libexec/work` keeps only the settings and the issue's lock. The container's mounts and environment do not change (#1446).

### Adopter action

`console flags pause show` and `console flags pause read` are gone: a script
which called one of them now gets 64 and the usage. The words of the flag are
what `tehas status` prints, and the object is what `tehasbot status` publishes
in `live/status.json` under `pause.flag`.

A filter, script or search that looks for `STUCK: ` in pull request titles
now looks for `HALT: `.

## v0.24.0 (2026-11-02)

### Changes

- `tehas-cycle cycle` reports every cycle: the report of `libexec/cycle` in bash is gone, and so is the cycle's shadow that compared the two. `TEHAS_CYCLE_REPORT` takes only `rust`, which changes nothing; `bash`, or any other value, is exit 78. Going back to the bash report means installing an earlier release (#1396).
- The gate fails when `cargo test` leaves anything in its TMPDIR, and the workspace's tests make their directories with one guard that removes them (#1445).

### Adopter action

- An instance whose `instance.env` sets `TEHAS_CYCLE_REPORT=bash` starts no cycle after the update: take the line out, or set it to `rust`.
- `~/tehas/state/cycle-shadow.on`, `~/tehas/state/cycle-shadow/` and `~/tehas/logs/cycle-shadow.log` are read by nothing now, and can be removed.

## v0.23.1 (2026-11-02)

### Changes

- A program of the workspace whose standard output is closed early (`tehas status | head -1`) ends 141 without a panic, instead of 101 with "failed printing to stdout: Broken pipe".
- The park comment of a cycle that stopped with its pull request open names it (`stopped with pull request #N open`, `(draft)` for a draft) instead of saying it stopped without one.
- `tehas status` on a release candidate names the newest release and says the candidate is newer, instead of "newest unknown".
- The sandbox image builds with the Rust `RUST_VERSION` names in host/versions.env, with rustfmt and clippy, instead of the stable toolchain the pi-rukas base happened to carry; the build stops when rustc answers another version.

### Adopter action

None.

## v0.23.0 (2026-11-02)

### Changes

- `tehas-cycle cycle` starts and supervises a cycle, and `libexec/cycle` loads the settings and holds the lock for it.
- A planning turn (`tehas plan`) runs in the console; libexec/plan is a path that execs it.
- The poll tries a GitHub read that failed again, within the bounds of its retry rule, and logs gh's own words for a read that still fails (#943).
- tehas-mcp and analytics declare the Rust 1.89 that tehas-core needs.
- A product's dependencies are installed by the factory, in the sandbox, from the lockfiles at the root of its commit and one directory down (bun, npm, pnpm, yarn, cargo, uv, poetry, go, bundler, composer), or from `.pi/install-cmd` when the product names its own. `tehas work` runs the install in the cycle's workspace before the cycle starts; a failed install or a tool the image lacks starts no cycle (exit 78). `tehas check-product` lists the installs, and `--sandbox` runs them in its clone and the gates in a worktree of the clone, as in a cycle (#1404).
- `tehas check-product` and `tehas init-product` work under `~/tehas/tmp/<name>`, the product's repository name.

### Adopter action

None. A product whose `.pi/worktree-setup` links its dependencies from the main checkout now finds them there; one whose install the lockfiles cannot tell can name it in `.pi/install-cmd`.

## v0.22.1 (2026-11-02)

### Changes

- Dependencies updated: the workspace's crates within their versions; on the host Node 22.23.4, gh 2.103.3, bun 1.4.4, jq 1.8.2, parallel-cli 0.9.4, Rust 1.99.1, rustup 1.29.2 and codebase-memory-mcp 0.12.1, each by checksum or lockfile.
- update's lock waits and its record of steps owed are read by the console; lib/update-steps.sh is gone.
- The console workspace moves to rusqlite 0.41 (bundled SQLite 3.54.0), sha2 0.11 and signal-hook 0.4.
- Pi on the host is 1.4.0, the version pi-rukas is verified against.
- Playwright in the sandbox image is 1.64.1 (Chromium 156).
- ctx7 on the host is 0.8.2.
- Caddy 2.11.7 for the docs server, the router, the previews and the MCP server's container.
- The resize page says what each exit of `tehas drain` means before a restart, and its live virtio-mem command uses `--live`.
- factory_decisions answers an easy merge's start line, and its words are checked against the dispatcher's source.
- CI checks out with actions/checkout v7.0.1.
- Release candidates: `scripts/tag-release.sh --rc` tags `vX.Y.Z-rc.N`, published as a prerelease; `tehas update` never moves to one unless `--to` names it, and `tehas api` and `tehas status` read candidate versions.

### Adopter action

- After the update, run `./bootstrap.sh user` (the update's `later:` line
  says so): it installs the new tools into `~/tehas/bin`. The update rebuilds
  the sandbox image, since its jq, codebase-memory-mcp and Playwright pins are new.

## v0.22.0 (2026-11-02)

### Changes

- The console drops verbs nothing calls (label actor, label pause-holds, every shipped verb but page), keeps one copy of the host names and of the version compare, and bash loses four functions only tests called.
- `tehas history` runs in the console, in process, with its output unchanged; `libexec/history`, `lib/history-listing.jq` and `lib/history-repeats.jq` are gone, and an instance without a valid `TEHAS_REPO` now gets exit 78.
- tehas export is a verb of the console and libexec/export is gone. An invalid TEHAS_REPO or an unreadable file of models now stops it with 78, it makes no directory on a refused argument or a link into the home, and it no longer takes a console from the PATH.
- tehas setup runs in the console. libexec/setup is left with finding or building the console, and tehas setup --help reads the console's text.
- `tehas dev` and its login start from the console; `libexec/dev` and `libexec/dev-login` are thin paths kept for the argv pin and the sudo rule. Nothing changes for a person.
- `console run` is the one way into a command under the settings: libexec/with-settings, clean, preview, protolab, refresh and init-product and lib/disk.sh are gone, libexec/dispatch, review, improve, check-product and github-token are a line each, and an update restarts tehas-top.service.
- `factory_decisions` lists the dispatcher's `hold` decisions beside start, skip, wait and drop.
- A refresh's brief tells its developer to run the gate in `.pi/verify-cmd`, not an unnamed gate.
- The resize manual says it applies only to a host that is a virtual machine under libvirt; a container host needs a drain before a restart.

### Adopter action

None.

## v0.21.0 (2026-11-02)

### Changes

- `tehas status`, `disk`, `state`, `limit`, `pause`, `analytics` and `tehasbot health` run the console directly, and seven wrapper scripts are gone.
- The measure of an issue and the free-disk reading are the console's: `console size` and `console disk free` replace the jq and df in lib/sizing.sh and lib/disk.sh.
- The cleaner's image names and the held set are the console's, and libexec/clean is a wrapper.
- `tehasbot refresh` runs in tehas-dispatch; each GitHub call has a 30 s bound.
- check-product and init-product run in the console.
- tidy is a console verb, `console tidy run`; `libexec/tidy` is gone.
- tehas top and tehasbot top run in the console; libexec/top, libexec/top-publish and lib/top.sh are gone, and an update restarts tehas-top.service.
- tehas api, resume, drain and labels run in the console; the labels live in host/labels.tsv and the update's labels step follows that file.
- tehas stop runs in the console; libexec/stop is gone.
- `tehas mcp` runs in the console and `libexec/mcp` is gone; a new console no longer restarts `tehas-mcp.service`, a new server binary still does.
- The store answers the approval, plan and settings views itself; lib/store.sh loses its jq shapes.
- What an image says and what a runner left are read by tehas-cycle (`caps`, `runner`); sandbox/build.sh needs libexec/tehas-cycle beside it.
- Image descriptions and the private names are verbs of tehas-cycle; lib/describe.sh and lib/private.sh are gone.
- `tehasbot improve` runs in the console, and its unit allows 90 minutes, longer than the analyst's 60-minute bound.
- The previews' network is checked and made by the console (`console preview network`); `install.sh` no longer sources `lib/edge.sh`.
- A planning turn's preparation, docker wait and end moved from `libexec/plan` to `console plan`.
- The GitHub App token is made in the console, and the JWT and the token reach curl on standard input, not on its command line.
- The rules of `tehas.slice` are the console's: `console slice` answers for the commands and `lib/slice.sh` is wrappers.
- `tehasbot protolab` runs in the console; every page rebuilds once, and each gh call of a pass is held to 30 s.
- tehasbot preview runs in the console; libexec/preview only loads the settings, and lib/edge.sh is gone.
- The docker options of every container come from one Rust builder (rule 4: nothing widens).
- tehas index is a program.
- tehasbot review is prepared by the console.
- tehas dev starts its session from Rust.
- What follows a cycle's record, from the live view to the next poll, is done by tehas-cycle; a pinned cycle runs its own copy of it.
- The Rust report says a repeat park, a develop timeout's last attempt and a quiet stop, has no outage fallback, and the shadow's log names the arm.
- A poll and a cycle can write to GitHub through one journal, and a poll's settle leaves the actions of a running cycle.
- tehas-cycle can report a cycle through the action journal, with TEHAS_CYCLE_REPORT=rust; the deadline is the time limit less the handoff allowance.
- The poll is tehas-dispatch alone: the bash poll is removed, `TEHAS_DISPATCHER=bash` stops with 78, and a missing program stops with 78.
- `lib/planning.sh` and `lib/live.sh` are removed, and an install takes them off a host.
- The libraries lose the functions only the bash poll called.
- The dispatcher's shadow is removed: the poll's unit appends to `logs/dispatch.log` and nothing else.
- The bash left behind by the poll's removal is gone: `lib/limit.sh` and five functions only tests called.
- `tehasbot status` is a verb of the console; libexec/status, lib/status.sh and lib/analytics.sh are gone.
- The watch of a cycle is `tehas-cycle watch`, and `lib/headless.sh` is gone.
- A start is approved, read and measured in `tehas-cycle start-check`, and `lib/sizing.sh` is gone.
- The workspace, the push check and the image record of a cycle are `tehas-cycle prepare`, and `lib/improve.sh` is gone.
- models.json is read by the programs; lib/models.sh is gone.
- Who applied a label is read in one place, the console.
- The files of an issue and of a reply are fetched and judged by libexec/attach; lib/attachments.sh is a thin wrapper.
- `tehas_load` asks the console, and `lib/config.sh` is a thin loader. A load needs `libexec/console`; `install.sh` builds it first.
- tehas update reads, checks and switches releases in the console; lib/update-release.sh is gone.
- tehas update runs its follow-ups in the console; a --to to a version before this finishes with console.prev.
- install.sh asks the console which steps a changed file owes.
- libexec/update is a thin wrapper round the console; a console that does not start stops an update, and the manual says how to recover.

### Adopter action

Remove `TEHAS_DISPATCHER=bash` from the settings if it is there: the bash poll is
gone and that value stops every command with 78. `rust` and a blank value still
load.

Settings now need `libexec/console`, so a host needs its update to finish:
`install.sh` builds or installs the console first, and a command with no console
stops with 78. A `models.json` whose `providers` is not a map now stops the poll
with 78.

An update now runs in the console. If a release's console does not start, it
cannot update itself: recover with `~/tehas/versions/<previous>/install.sh`, as
the manual's troubleshooting page says.

## v0.20.1 (2026-11-01)

### Changes

- The MCP tool `factory_disk` is served. v0.20.0 described it in the manual
  only (#1200).
- `tehas disk` reads `instance.env` past a comment or a blank line, so it now
  includes `TEHAS_SCRATCH_DIR`. Disk and setup share one reader of the file
  (#1201).
- `libexec/status` is told when the poll ran it, and reports `from_poll=yes`
  (#1202).
- The energy sampler is `console energy`, and `libexec/energy` is gone. It no
  longer falls back to `fleet` (#1225).
- `libexec/attach` composes what a cycle is told it was given. A cycle given
  nothing that has a record now says the record could not be read when attach
  is missing, and a start stops when a kept manifest cannot be compared
  (#1233).
- `scripts/verify.sh --changed` runs `cargo test -p` for the crates a change can
  affect, not the whole workspace (#911).
- Golden files pin every container's whole argument list, in order (#1234).
- A factory pull request whose issue carries `needs-human-attention` loses
  `STUCK: ` when it is proven fine to merge: clean on GitHub, and the last
  six-pass review is newer than its head and lists nothing above MEDIUM (#1305).

### Adopter action

Set `PI_ENSEMBLE_SUBAGENT_PROVIDER` or `TEHAS_ENERGY_URL` for the energy sampler,
or set `TEHAS_ENERGY=off`. With none of them `console energy` exits 78 and its
service retries every 15 s.

## v0.20.0 (2026-11-01)

### Changes

- `scripts/test.sh` sizes its pool from the memory it runs in as well as the
  CPUs: at most two tasks a GiB of `/sys/fs/cgroup/memory.max`. On a 48 CPU host
  that is 8 in `check-product`'s sandbox and 24 in a cycle's container, where
  the kernel used to kill shellcheck. `TEHAS_TEST_JOBS` still wins (#1182).
- A factory pull request's title says `WIP: ` while a cycle works on it,
  `STUCK: ` when it waits for a person and nothing when it is ok to merge. Each
  poll and each cycle's end keep it true, and `tehas api` names the feature
  `pr-title` (#1179).
- A `tehas:plan` session from an allowed person that drafts a plan with no open
  points makes it the issue's text and starts a cycle, with no tick. This
  changes who approves a build: that person's `tehas:plan` does, and nobody
  reads the plan first. With any open point, in a `tehas:refine` session, or
  from the millwright, it asks as before (#1178).
- `tehas-cycle finish` opens a draft pull request from a finished cycle's
  branch (#1131).
- A millwright's guidance comment lifts the hold on a parked issue, and its
  `action=retry` and `action=change` notes now reach the cycle. Before, they
  were all lost. A failed read of a parked issue's comments keeps the hold and
  says nothing on the issue (#1130).
- `tehas disk` says how full a host is and what fills it, and
  `tehas disk --publish` writes that to `live/disk.json`. It leaves out
  `TEHAS_SCRATCH_DIR` for now (#1201). The MCP tool `factory_disk` is described
  in the manual but not served yet (#1200) (#1110).
- The MCP server has a key that sees only what the dashboard shows. A full key
  now serves only known tools, and a setting given twice is refused (#1146).
- `tehasbot clean --dry-run` prunes nothing. Before, it really ran
  `docker builder prune`. It now counts the bytes it would free (#1111).
- `tehasbot clean` logs the size of the cargo build output of a manual session,
  `~/tehas/dev/<name>.state/target`, on every run, and takes it only under
  `TEHAS_CLEAN_MIN_FREE`, once it has gone untouched for `TEHAS_CLEAN_AFTER`
  hours, and only of a clone whose session is closed. `tehas dev` now holds a
  lock for the whole session, `~/tehas/state/dev/<name>.lock`, so a second
  session of the same clone waits for it (#1112).
- Status leaves health to the poll when the poll runs it (#1169).
- Health copies the slots of `live/dispatch.json` only when they have the shape
  the status API promises (#1170).

### Adopter action

Tell whoever applies `tehas:plan` on your instance that the label can now start
a cycle.

## v0.19.2 (2026-10-31)

### Changes

- An idle poll runs `tehasbot status` only when its file is five minutes old,
  not on every poll (#1153).
- A poll reads the comments of blocked issues side by side and the states of
  their blockers in one call, not one or two calls per issue in turn (#1161).
- `analytics sessions --out` and `analytics outcomes --out` write their file
  only when a run changed. Each leaves a `.stamp` file beside its output to
  tell (#1162).
- The watch loop of `tehas work` reads a cycle's step and notice from the
  console, not from seven processes every 10 s (#1082).
- Health no longer calls a cycle failed when it ended closed because its issue
  shipped (#1133).
- One lock probe in tehas-core answers for the store, the dispatcher, the
  health page and the cleaner, so they agree about one lock (#1098).
- `tehas-merge` says `model: true` on every stop after a session and only then,
  takes `--head` and `--base` in upper case, and no longer prints `calls`. A
  command that fills its pipe no longer waits out the 900 s bound, and output
  it cannot read whole refuses the merge (#1149).

### Adopter action

None.

## v0.19.1 (2026-10-31)

### Changes

- `tehas setup` with a GitHub App runs `install.sh` before it clones on a first
  install. The app's `gh` and git helper come from the install, so the clone
  had no login and setup stopped (#1154).
- The settings check refuses `auto` for the cycle and container counts until
  cycles can use it (#1107).
- The GitHub token renewer runs in Rust, logs a failed renewal and tries again
  sooner (#1079).
- A cycle tries its end comment three times and exits non-zero when its end is
  not on record (#1080).
- One report type in tehas-core names the fields and why words of
  `live/dispatch.json` (#1097).
- The watch loop stops a cycle by the cycle's own clock, not the wall clock
  (#1070).
- The shell tests build their binaries with no debug info
  (`CARGO_PROFILE_DEV_DEBUG=0` on that one cargo command), which is most of
  the size of `console/target/shell`. The gate's own `cargo test` keeps its
  debug info (#1115).

### Adopter action

Replace `auto` in `TEHAS_TICKET_CONCURRENCY` or `TEHAS_SLICE_CONTAINERS` with a
number, if an instance has it. Otherwise none.

## v0.19.0 (2026-10-30)

### Changes

- `TEHAS_SCRATCH_DIR` is a new optional setting. Set, a cycle's `/tmp` is
  `<dir>/<name>-<issue>` on that disk in place of the tmpfs in its memory. It
  needs a file system of its own, because nothing limits a cycle's size inside
  it. Unset, nothing changes.
- A cycle removes the build output of its workspace as it ends, where the
  hourly cleaner took it after 24 hours or under 30 GB free. Sources, `.git`
  and sessions stay.
- A planning question's boxes get a comment of their own: the plan text, then
  the question, so ticks land on the right box (#1118).
- `bootstrap.sh clock` writes the chrony drop-in on a host that runs chrony. It
  asked `timedatectl` and wrote nothing on a real host (#1106).
- `tehasbot status` finds the shipped issues that lack `tehas:shipped` with one
  call to the console, where it took two processes (#1083).
- `lib/shipped.sh` is gone. `tidy` and `status` call the console directly
  (#1076).
- A new logo. It is the favicon in every theme. The paper, beesknees and
  beesknees26 themes also show it in the header and on the share card. The
  pixel theme keeps its animated factory and its share card.
- The edge router answers `/fun/theme.css`. It rewrote the path before it
  stripped `/fun`, so the rewrite never matched and the Protolab got a 404 for
  its theme.
- `tehas state pack -` and `tehas state unpack -` move a stopped factory's
  `state/`, `repos/`, `live/` and `mcp/` to another machine as one tar, and
  `tehas api` lists the feature `state-move`. The live token is not moved.
  See the factory API.
- The state store has a read-only verb `store copy --to <file>`: a consistent
  copy of the store at a name the caller gives.
- `tehas limit set` leaves the checking of its arguments to the console. A bad
  argument with missing instance settings is now exit 78, not 64, and
  `tehas limit set --json ...` is accepted.
- `tehas:lean` chooses the lean driver for one issue and its approval record
  binds the choice. Lean cannot run yet: it needs pi-rukas#1920, so `tehas work`
  refuses such a start with 78, and the issue is parked with what to do. Classic
  never runs in its place. An issue without the label runs as it did. Only the
  Rust poll reads the label: the bash poll starts nothing on an issue that
  carries it.
- Analytics records which driver ran each cycle, and `tehas analytics report`
  compares the drivers in a `drivers` key and a `Drivers` table. Runs from
  before read as classic.
- The analytics database moves to schema 3, in place, with no loss. Empty
  token counts are no longer zeros: `versions.medianTokens` and
  `tokens.perShipped` leave those runs out, and a pair's median rests on at
  least three runs that reported usage.
- The dispatcher chooses an easy merge or the full refresh for each refresh
  start, behind `TEHAS_EASY_MERGE` (off). With it on, a pull request whose
  approval has had no easy merge yet starts as one, its approval record is
  written with the store's `--easy` mark and the dispatch log reads
  `start #<issue>: easy merge of PR #<n>`. The store answers `easy` for an
  approval, which is how the poll knows the one merge is spent. The full
  refresh runs instead when the last easy merge pushed nothing, or pushed and
  the pull request then failed the check `TEHAS_BRANCH_CHECK` names, or
  conflicts again; with no check named, only a new conflict asks for the full
  one, and a pull request whose check is still running waits. An easy merge
  counts against `TEHAS_REFRESH_MAX` like any refresh. Until part 3 lands the
  container still runs the full refresh, so today only the record and the log
  line differ (#1031).
- A cycle the dispatcher stops for being quiet says so in its comment and its
  end record (#1078).
- `tehasbot health` does its work in one console command, `console health run`,
  and `libexec/health` is a short wrapper. A run starts about half the
  processes, and what it checks is unchanged (#1084).

### Adopter action

Run `tehas labels` to make `tehas:lean`.

Roll back to a release before schema 3 only if you accept this: an older
program moves a schema 3 `state/analytics.db` aside whole and starts a new one.
A second rollback replaces that kept copy.

## v0.18.0 (2026-10-30)

### Changes

- The counts of cycles and containers can follow the host: `auto` for
  `TEHAS_TICKET_CONCURRENCY` and for `TEHAS_SLICE_CONTAINERS`. A number keeps
  working exactly as it did, so no instance changes unless it chooses to. With
  `auto` the dispatcher works both counts out on every poll from what the poll
  reads anyway: `tehas.slice`'s `MemoryMax` over `TEHAS_CONTAINER_MEMORY` (8g)
  for the containers, and `nproc` over `TEHAS_CYCLE_CPUS` (4) for the cycles,
  each capped by `TEHAS_CYCLE_CEILING` (16) for an endpoint that cannot serve
  what a big host asks for. A VM given more CPUs or memory is used at the next
  poll, and one that lost them holds new starts from the next poll: a running
  cycle is never stopped. `tehas status` prints the count in force and what
  bounded it (`slots     cycles auto: 6, cpu-bound (...)`) and the status
  object carries the same as `room.slots`. The arithmetic is in the
  dispatcher's Rust, in `console/dispatch/src/slots.rs` with its tests; a host
  whose reading answers nothing is held to one cycle and two containers rather
  than given the ceiling (#1041).
- The millwright's feed, off by default: with `TEHAS_MILLWRIGHT_FEED=1` the
  millwright's `tehas:ready` starts the first cycle of an issue an allowed
  labeller wrote, its text unchanged since, at most
  `TEHAS_MILLWRIGHT_MAX_FEEDS` (2) at once. The Rust dispatcher only. The
  queue's page now asks GitHub for each issue's author and creation time.
- A health file that could not read the failed units says so. When the
  `systemctl --user --failed 'tehas-*'` read does not answer, `libexec/health`
  leaves `--units` out and the console writes `checks.units` as `null` instead
  of `[]`, so the file carries no units check rather than a passed one, and
  raises no warning from a list it never read. An empty read is still `[]`
  (#1055).
- `tehas.slice` follows memory added to a running host: `bootstrap.sh slice`
  also installs a udev rule and `tehas-slice-reload.service`, a rate-limited
  oneshot that reloads systemd when a memory block comes online, so the
  slice's `MemoryMax=75%` is worked out against the memory the host has now.
  `bootstrap.sh check` reports the rule and the unit beside the slice (#1040).
- `bootstrap.sh clock` sets a VM up so its clock is right within seconds of a
  restore: qemu-guest-agent, and chrony allowed to step the clock at any time
  (#1044). `tehas-cycle clock` measures a cycle's running time on a clock that
  stops while the VM is saved (#1042, part 1).
- The manual: [Resize or restart the host](/resize), a host's CPUs and memory
  changed live, and a hypervisor restart that saves the VM with its cycles
  running, without a drain (#1045).
- The easy merge in Rust: the crate `tehas-merge` and the store's easy mark,
  part 1 of #1031. The store moves to schema 9 and migrates in place.
- `tehas update`'s edge step no longer takes over the Protolab server of before
  v0.3.0 (#1064).
- `tehasbot status` logs a WARN line whenever it writes no snapshot (#1056).
- The approval record's shape checks refuse a value with a newline on the end
  (#1029).
- Smaller bash: retired settings are refused by one loop (#1068), the dead
  `tehas_top_host` and `console top host` go (#1071), and the cycle's end drops
  the fallback for runner images without a schema 5 result (#1065). The
  ceiling is lower.

### Adopter action

- Run `sudo ./bootstrap.sh slice` on each host to install the memory-online
  rule and its reload unit. Without it the slice keeps working as before, and
  memory added to a running host reaches it only at the next daemon-reload.
- On a host that is a VM, run `sudo ./bootstrap.sh clock` once, so the clock
  is right soon after a restore.
- The store migrates to schema 9 on its own at the update: no drain is needed.
- The millwright's feed and `auto` slot counts are off until an instance sets
  them.

## v0.17.0 (2026-10-29)

### Changes

- The mask that the console, its live file and the MCP server's logs share
  hides more: a provider key written as a literal `apiKey` or `backupApiKey`
  in `$HOME/.pi/agent/models.json`, where before it hid only the value of a
  `TEHAS_MODEL_KEY_<NAME>` setting. The file is read once per run, as a host
  file is read elsewhere: no link is followed, and over 1 MiB it is refused.
  A missing, unreadable or malformed one adds nothing, and so does a value
  that names a variable, holds white space, is under 8 or over 512 characters,
  or is past the first 64 of the file (#986).
- `TEHAS_MILLWRIGHT_LOGIN` takes a GitHub App's login, `<slug>[bot]`, as
  `TEHAS_BOT_LOGIN` does. Before, the setting refused it with 78, and since an
  invalid setting stops every command, the dispatcher stopped too. The
  millwright's labels, comments, ticks and replies count whether GitHub names
  the App `<slug>[bot]` (REST) or `<slug>` (GraphQL), and no other account
  does. The approval record and the planning record name an App millwright
  without `[bot]`. Loading the settings now also stops with 78 when the
  millwright is `TEHAS_BOT_LOGIN`, in either form (#1051).
- Four MCP tools to follow a factory without SSH (#1027). `factory_events`
  gives the lines of `dispatch.log` and `refresh.log` after a cursor, masked,
  each with a kind; the cursor follows a copy-and-truncate rotation and names
  a log it lost in `gaps` (#1023). `factory_decisions` lists the dispatcher's
  last start, skip, wait and drop decisions, from the last 1 MiB of
  `dispatch.log` (#1024). `factory_park` says why an issue's last stopped run
  of the last 30 days stopped: the park marker's fields and the runner's
  result (#1025). `factory_sessions` and `factory_failures` name the sandbox
  image of each run (`image`, `imageBuilt`), and `factory_failures` can split
  a version pair by image (#1026).
- A planning turn records the sandbox image it started in, through
  `state/plan-<n>.json`, and the Rust cycle report passes the image's build
  time to analytics as `libexec/cycle` does (#1026).
- Health no longer says the last cycle failed while a cycle with no known
  start is running (#1001).
- An issue closed by a merged pull request is marked shipped even when its
  close event names a commit (#1028).
- Footers spell the version as `tehas`, not `TEHAS` (#1012).
- The store's concurrency test and the flags clock test no longer fail on a
  loaded host (#1022).

### Adopter action

None. A factory whose `TEHAS_MILLWRIGHT_LOGIN` line was commented out because
it held a `[bot]` login can have it back.

## v0.16.2 (2026-10-29)

### Changes

- `tehas tidy` decides its label changes in the console. The names it takes
  off, the answer of the search and which issue the read of what closed them
  is asked about are `console tidy`'s (`console/src/tidy.rs`, with its Rust
  tests beside the source); the command keeps the settings, the two searches
  and the label edits, and went from 216 lines of bash to 183. Nothing changes
  for users: the same labels come off, and `tidy --dry-run` says what it said
  before (#956). The shell test now pins all nine names end to end, so the list
  the console holds is the list a poll searches for, takes off and logs; the
  manual names `tehas:refine` among them.
- A drafted plan in a `tehas:plan` session offers only **Update this
  issue** and **End this planning session**. **File as a new issue** stays
  for `tehas:refine` sessions, which exist to file one (#1010).
- Less bash: the lines and the `--json` object of `tehas status` and the
  frame of `tehas top` are drawn by the console. `console status show|json`
  and `console top frame` replace the jq of `lib/status.sh` and `lib/top.sh`,
  with the same words, the same object and the same exit statuses (#888).
- Less bash: the health file is built by the console. `console health
  report` replaces the jq of `tehasbot health`, with the same checks, the same
  `output` and the same file; the command keeps the store calls, the failed
  units and the publish (#889).
- The work order on the dashboard shows CREATED, CHANGED, CLOSED, RUNS,
  TOKENS, TIME and ENERGY for each issue the snapshot lists, and leaves out a
  figure it does not have instead of showing `-`. `analytics orders` writes
  `live/orders.json` (runs, seconds and tokens per issue), which `tehasbot
  status` runs before its report and removes when analytics is off; the
  shipped list's query asks for title, URL and dates again (#994, #995, #996,
  #997).

- The gate's kept pass no longer misses a same-size edit made in the
  second of the last index write: its copy of the index keeps the index's
  time, so git checks that file again (#983).
- Less bash: `tehas pause` and `tehas resume` hand the pause flag to the
  console. `console flags pause show|set|clear|read` reads, validates, writes
  and prints `~/tehas/state/pause.json`, the same file in the same shape with
  the same words as before, and the two commands keep only their settings,
  their argument checks and the hand-off; `tehas resume` still reads the
  `tehas:pause` label of the control issue itself, because only `gh` does that.
  `flags pause clear` takes a name of the flag away only when it holds a
  regular file of this account, so `tehas resume` never follows a symlink left
  under one of them and says so instead (#962).

### Adopter action

None.

## v0.16.1 (2026-10-29)

### Changes

- An update needs no drain. Each cycle runs from its own copy of `bin/`,
  `libexec/` and `lib/` in `~/tehas/run`, made by `tehas-cycle run` when its
  unit starts, and a planning turn the same way. Running cycles end on the
  version they began on, and the slots stay full through an update (#988).
- The business page orders its panels as the production line, the last 10
  days, the issue board with the open epics beside it, and the console
  (#1002).
- The pixel and business footers show the pi-rukas version of the sandbox
  image beside the tehas version. `host/sandbox/build.sh` writes it to
  `~/tehas/fun/rukas-version.txt` (#998).
- The filing decisions of `tehasbot review` move from bash into the store,
  with Rust tests; the bash keeps the GitHub calls (#987).

### Adopter action

Drain once more for the update to this release (`tehas drain --wait 3600`,
update, `tehas limit clear`): the cycles running now started before they had a
copy of their own. Later updates need no drain.

## v0.16.0 (2026-10-29)

### Changes

- The floor and the business page show the open epics as a stack: one row
  per epic with a block per sub-issue and `n/m closed`; a click lists the
  sub-issues. `tehasbot status` writes `live/epics.json` at every poll from
  `console epics`. Only sub-issues of `TEHAS_REPO` are named; others are only
  counted (#981).
- The business page shows the console of the running cycles, with a tab per
  running cycle and one for the last ended cycle (#937).
- The business line sits on one row while it fits, and has a Planning stage
  while an open issue carries `tehas:plan` or `tehas:planning`.
  `status.json` gains `planned`, the list behind the `planning` count (#976).
- `tehasbot review` files its findings as one issue in `TEHAS_REVIEW_REPO`
  for a person to triage, labelled `tehas:improvement` and never
  `tehas:ready` (#508). With `TEHAS_REVIEW=1` the new `tehas-review.timer`
  runs it once a week; the timer is installed but not enabled (#509).
- `tehas work` sets a cycle's child bound from `TEHAS_CHILD_TIMEOUT`
  (default 7200 s, at most `TEHAS_WORK_TIMEOUT`) and one verify bound,
  instead of leaving both to pi-rukas's defaults (#932).
- An idle poll costs less: the poll takes its GitHub token once and gives it
  to every `gh` it runs, and to the tidy, status and health it starts at its
  end (#938, #965); it asks the store its per-issue questions in one
  `store batch` call, not about 43 (#941).
- The Rust dispatcher fails closed on what GitHub leaves out. A rename with
  no time counts as after the approval, and a check run is green only on
  `success`, `neutral` or `skipped` (#961). A parked refresh with no start
  time counts as a park since the approval (#970). An open journal action
  with a missing or malformed id, issue or time is left open with a warning,
  not settled as 0 (#967). A `poll-begin` answer with no time makes no write
  (#971). A hold whose comment failed is told again on the next poll (#959).
- The mask that the console, its live file and the MCP server's logs share
  hides more: the value of every setting the program was started with whose
  name says it is secret (a name with TOKEN, SECRET, PASSWORD, PASSWD, KEY or
  CREDENTIAL in it), as literal text wherever it appears; any upper-case
  assignment of such a name; and keys in the shape model providers give
  (`sk-` and a long run) (#984).
- `console forge` gives bash one command over the forge interface: labels,
  label events, who approved, and putting a label on or off (#948).
- The MCP server has a `factory_search` tool: a bounded search of a
  session's masked logs, by issue or by session ids, with a cursor to go on
  (#839, #946).
- Tests can make one chosen `gh` call fail (#942), and the dispatch tests
  stub health unless a case reads it (#963).
- Which open pull requests get a preview is chosen by the console
  (#892, `console preview choose`, console/src/preview.rs): the rules of
  which pull request is ours (a head in the product repository, opened by an
  owner, member or collaborator), which of those are the newest
  `TEHAS_PREVIEW_MAX` and which say "over-limit", and when a list is not one
  the previews may be chosen from, all move from bash to Rust. `libexec/preview`
  keeps the paging of GitHub, the builds and the removals, and loses the four
  jq programs that made the choice; the 31 lines they took pay for the call to
  the console, the reading of the pages, and the three helpers of the choice,
  so the tree's bash does not grow and the ceiling goes down with it. A
  console that is not installed builds no previews (78) and says to run
  `install.sh`. Nothing changes for a preview that serves: the same list, the
  same names, the same notices.
- The Protolab's pages are written by a Rust verb, `console protolab`, and not
  by the jq programs of `libexec/protolab`. The page of a ticket, the lab's
  front page and `live/protolab.json` are made in `console/protolab.rs`, which
  also reads the attachment links of a ticket. The command keeps the settings,
  the calls to GitHub, the downloads and the order of the work. The pages are
  the pages they were, line for line. A host needs the console installed
  beside the command, which `install.sh` does: a pass that finds none says so
  and exits 78 before it calls GitHub.
- The limit of the factory is read, checked, written and printed by the
  console (`~/tehas/libexec/console flags limit`), not by bash
  (`libexec/limit`, `lib/limit.sh`), which are thin callers of it now (#895).
  `tehas limit` and the pages of `tehas status` say the same as they did.
- What closed an issue is now the console's to decide. `console shipped`
  (`console/src/shipped.rs`) holds the page of the read, its GraphQL query and the
  rule that reads its answer, and `lib/shipped.sh` is the names of those verbs and
  the call of them: `tehas tidy` and `tehasbot status` ask the same verb the same
  question, so the label one gives and the list the other shows cannot drift.
  Neither command runs without the console beside it, as `tehasbot clean` already
  requires, and says to run `install.sh` when it is not there. The whole-answer test
  is a verb of its own (`console shipped whole`) rather than a jq program in the
  library, and `tehas tidy` no longer reads the errors key before asking the
  console: the one rule is read once. Nothing a host
  configures changed (#893).
- The forge interface, and its GitHub adapter, as a library: `tehas_core::forge`
  (#947). One trait in tehas terms - an issue's labels, the newest event of a
  label, who applied the label that approves work, and a label put on or taken
  off - and a `GitHub` adapter that backs each term with labels as the bash
  does today, reading the events with `--paginate` and running gh through a
  `GhRunner` so its rules are tested without gh or a network. The approval
  term reads applications alone, as `tehas_label_actor` does: a label taken
  off answers the state term, never who approved. A caller asks the same term
  of any label - `applied_by(issue, label)` answers who put `tehas:urgent` on
  an issue, and `approval()` is that term of `tehas:ready`. The adapter runs gh
  through a `Bounded` runner that holds the program, gives one call a bound of
  its own and stops the group with TERM and KILL, so no gh can hold a poll and
  the lock it carries. A removal takes its label encoded and reads 404 only
  where the status sits, so an error page that happens to carry the three
  digits is not read as a label taken off. Nothing calls it yet: the
  next issues of #800 give bash a command for it and move
  `libexec/tidy`, `libexec/status` and `lib/labels.sh` onto that command.
- The Rust poll no longer takes an approval from a label timeline GitHub cut
  short. A page asks for 100 open issues at a time and 100 label events per
  issue, and GitHub answers a page over its budget for nested items with
  timelines cut short and no error: on 2026-10-28 the page gave one issue its
  oldest 49 label events and the issues after it none at all. The guard read
  the timeline only for a label no event applied, so a cut one that still
  held an older application of the label was taken for the whole story, and
  the poll skipped the issue on every poll with the line that its earlier
  approval had started a cycle already. An issue's events are now read from
  the REST list when the newest event of a label the issue carries is not an
  application or the label has no event, and the open issues are read in
  pages of 25, which stays well under that budget. The page count, not the
  points, is what the poll pays in for those pages: each one is a `gh`
  process run before any decision. The bot's own
  `tehas:running` mark is excepted from that comparison: it is applied by
  the bot alone, so guarding it would spend a paginated read on every running
  issue on every poll, and the park of a mark with no cycle behind it rests
  on the lock file rather than the timeline. The exception is the queue's
  own, not the guard's: the control issue is asked about with no label
  exempt, so a page that cut its `tehas:pause` history short cannot leave the
  factory running, and an issue the page gave no timeline at all is read
  again whatever it carries. (#928)

### Adopter action

None is required. `tehas tidy`, `tehasbot status` and the preview and Protolab
commands now need the console beside them: where an old
`libexec/console` lacks their verbs they exit 78 and say to run `install.sh`.

To run the weekly review, set `TEHAS_REVIEW=1` and `TEHAS_REVIEW_REPO` in the
instance and enable `tehas-review.timer` by hand: an update installs it but
does not turn it on.

## v0.15.2 (2026-10-28)

### Changes

- `scripts/check-bash-lines.sh` prints the room left on every run, and the
  lines over when over the ceiling (#931). A ceiling with a leading zero is
  read in base 10, and one of more than 18 digits is refused as no number.

### Adopter action

None.

## v0.15.1 (2026-10-28)

### Changes

- The report's shadow names its files `state/cycles/shadow-<issue>.*`, where
  it named them `<issue>.shadow.*` (#923). A poll that ran while a cycle ended
  took `<issue>.shadow.park` for the record of an older tehas, stopped with 78
  and said to run `install.sh`. Only a host with `state/cycle-shadow.on` was
  touched, one poll at a time.
- An idle poll costs less (#871). A poll that wrote nothing to GitHub and
  started, stopped or turned nothing runs neither the status nor the
  analytics sample at its end; the next poll that does work runs them. Its
  cost is still recorded. A poll settles the action journal only when it holds
  an open action. The report counts a stretch with no sample as not
  available, so `availability` falls while a factory is paused or idle.
- Gate minutes per cycle in the analytics report (#870): each run records how
  many runs of the product's gate the cycle made and their time
  (`runs.gate_runs`, `runs.gate_ms`, and a table `run_gate_runs`), from the
  runner's progress log. The analytics database moves to schema 2.
- The MCP server's journal line names the tool of each `tools/call`, never
  its arguments (#836).
- `store review-issue` renders the six-lens review's findings as the title
  and body of an issue, in Rust (#883). Nothing files it yet.
- Tests: the dispatcher's apply tests, the store's busy and lock tests and
  the MCP server's deadline and logs tests wait out short bounds, not the real
  ones (#909, #908, #910); the installed programs keep theirs, and `tehas-mcp`
  takes `--io-timeout` for its tests only. The MCP outcomes test no longer
  fails when the clock reads 42.
- `scripts/verify.sh` keeps the whole output of each run's steps in a log,
  the newest 20 under `TEHAS_VERIFY_LOGS` (default `$TMPDIR/tehas-verify`),
  and a failed run names it on its last line, `log: <path>` (#930).

### Adopter action

- The analytics database moves to schema 2 with no migration. On the first
  run after the update the schema 1 file is moved aside whole, as
  `state/analytics.db.schema-1`, kept 365 days, and a new one starts: the
  ten-day report and `tehas analytics export` start empty. A program that
  reads the export, such as tehas-warehouse, must take schema 2.
- With `state/cycle-shadow.on` there, drain before you update (`tehas drain
  --wait`), then `tehas limit clear`: a cycle that ends across the update
  leaves its `<issue>.shadow.*` files, which stop every poll until removed.

## v0.15.0 (2026-10-27)

### Changes

- `TEHAS_SLICE_CONTAINERS`, 4 by default, sets how many containers
  `tehas.slice` holds. Each container's memory ceiling is the slice over this
  number, and admission, the CPU share and the pids limit follow it. Before,
  four was fixed.
- `tehas setup` checks the settings, asks GitHub and the endpoint and writes
  the instance's files in the console (`console setup files`, #882);
  `libexec/setup` keeps git, the clone and the install steps (452 to 201
  lines). What those first steps say goes to standard error, and
  `models.json` is written with its keys sorted. From a checkout with no built
  console, setup builds it with cargo first.
- A planned issue's title is the work in full. The first turn asks the console
  for its descriptor (`console plan descriptor`, `console/plan.rs`) instead of
  cutting the brief's first line and adding `(issue #<n>)` to it: the number
  goes on only when the title has fewer than six words and the whole still
  fits what pi-rukas keeps of a title, so a long title is never cut at a word
  boundary. A brief whose first line is `Title: <text>` is named by `<text>`,
  so a half of a split is named for its own work and not the whole issue it
  came from (#899).
- With `TEHAS_DISPATCHER=rust`, an open issue marked `tehas:planning` with no
  planning session on record is handed to a person: it gets
  `needs-human-attention` in place of the mark and a comment to apply
  `tehas:plan` again. GitHub can make a label change and still answer it as
  failed; the poll then took its turn back and the mark stayed, holding the
  issue and those blocked by it.
- With `TEHAS_DISPATCHER=rust`, a paused poll no longer reads the comments,
  parks, approvals and blockers of the issues it would decide on: only the
  queue and what its clean-up needs (#254).
- The dispatcher in Rust is the default: every poll is `tehas-dispatch poll`.
  It ran beside the bash poll as a shadow on tehas-tehas from 2026-10-26, and
  has run its queue since 2026-10-27. A failed read of GitHub names gh's
  error by the same fixed words as the bash poll's line (#254).
- `tehasbot health` warns when an idle poll costs more than its budget
  (`checks.poll_cost`): the medians of the last hour's polls that started no
  cycle, against `TEHAS_POLL_BUDGET`, by default `cpu=5,wall=30,writes=0`
  (#744).
- Gates side by side do not oversubscribe the host: the test runner holds
  back a new test file while the load average is at least the host's CPUs,
  where it was 1.5 times (#869).
- The MCP server has an eleventh tool, `factory_outcomes`: counts of how the
  runs ended for a year back, per version pair or per UTC week, from the
  analytics (#838).
- A park's comment offers a third box, **Retry from the issue alone**: a
  retry whose start names no comment of the issue or of its pull request, for
  when the discussion is what keeps a cycle stopping (#717).
- An idle poll, `tehas health` and `tehas status` run fewer processes: the
  store and the queue snapshot are read once per question rather than once per
  field (#736).
- A first planning turn passes `--issue <n>` when the image lists that flag
  for `plan`, so the planner does not take the issue for a duplicate of itself
  (pi-rukas v0.14.28 and later).
- `install.sh` reports a leftover staged sandbox recipe as stale and takes it
  back when it installs; the build test also checks that no step crossed the
  cut between the layers every instance user shares and those of one uid
  (#735).
- The business page shows the version in its footer.

### Adopter action

None. A host that wants more cycles side by side sets
`TEHAS_SLICE_CONTAINERS` and gives the host the memory for it. To keep the
bash poll for now, set `TEHAS_DISPATCHER=bash` in `instance.env`; it is
removed in a later release.

## v0.14.5 (2026-10-27)

### Changes

- A drafted plan offers **Update this issue** beside **File as a new
  issue**. The first makes the plan the issue's own title and text and ends
  the session: the discussion stays in the comments, and the last one holds
  the text the plan replaced. Apply `tehas:ready` to build it (#874).
- Every planning session gives the planner the issue brief,
  `lib/issue-brief.md`: what a good issue body is. The refine brief keeps
  only what is refine's own (#875).
- What a planning turn says is shaped in the console (`console plan`), not
  in jq. A host with no console beside `libexec/plan` runs no turn and stops
  with 78.
- `tehas export` copies in the console (`console export run`), one process
  for the whole export rather than one mask per file (#876). Protolab images
  are now copied byte for byte; before, the mask read them as text and
  replaced their bytes. A file that cannot be read fails its cycle (exit 1)
  instead of being left out without a word.
- The MCP server has a tenth tool, `factory_issue` (#837): `{"issue": N}`
  answers the stage the dashboard lists the issue under, its title, the step
  and status of a cycle that owns it now, and every run of it of the last 30
  days oldest first, with each run's id, so one call answers "what happened to
  issue N" instead of three. It reads only the files the server already reads
  and calls nothing.
- A park that repeats the last park of the same issue says so in its comment,
  and its history line carries a `repeat` count, so a retry on the same text
  is seen to be likely to stop the same way (#716).
- AGENTS.md: the rule that jq programs must also run on jq 1.7 goes, now
  that hosts, the sandbox image and CI all run jq 1.8.1 (#867).
### Adopter action

None.

## v0.14.4 (2026-10-27)

### Changes

- The poll tests' page stub parses in jq 1.7, the sandbox image's (#859): an
  object value built with `+` unparenthesised failed every cycle's gate
  inside its container while CI, on a newer jq, was green.
- A store migration in a second already taken writes its backup under the
  next free name (#863).
- AGENTS.md: keep jq to a minimum, and to what jq 1.7 runs (#861).
- `tehasbot clean` runs its steps in the console (`console clean run`), not in
  bash. What it removes and keeps is unchanged. A host with no console beside
  the command stops with 78 and says to run `install.sh` (#862).
- One jq everywhere (#860): `host/versions.env` pins jq 1.8.1 by its
  checksum, and the host (`bootstrap.sh user`, into `~/tehas/bin`), the
  sandbox image (ahead of the base image's jq 1.7) and CI all run it. A jq
  program that parses in one now parses in all three. Before, a test stub
  that jq 1.7 cannot parse passed CI and failed every cycle's gate (#849,
  #859). `bootstrap.sh check` reports jq's version against the pin.

### Adopter action

- After the update, run `./bootstrap.sh user` (the update's `later:` line
  says so): it installs jq 1.8.1 into `~/tehas/bin`. The update rebuilds the
  sandbox image with it, since its jq pin is new.

## v0.14.3 (2026-10-27)

### Changes

- `tehas drain` says drained only when no poll can still start a cycle
  (#795): after it writes the limit it takes the dispatcher's lock, bounded
  by `--wait`, so a poll that read the old limit has ended and its cycles
  are counted.
- A failed GitHub call in the poll names gh's error by words of a fixed list
  (#853), such as `ERROR: gh api graphql failed: HTTP 502`. Nothing else of
  gh's error is logged, since an agent can write it.
- A container that is starting does not hold the poll (#848): a
  `memory.stat` without `slab_reclaimable` yet reads it as 0, in the bash and
  the Rust dispatcher alike.
- A planned issue's title is the work, not "Plan issue #N" (#818): the first
  planning turn names the issue's title and then its number.
- A develop timeout leaves a note in the issue's body, and a second one on
  unchanged text offers no retry and points to `tehas:plan` (#832, #833).
- The install-list check names a new file under `bin/`, `lib/` or `libexec/`
  and says what to do with it, and the manual says a deliverable that
  creates one names `install.sh` and `test/install_lib.sh` (#784).
- The manual says how an issue's `Out of scope` section fences a cycle's
  work (#719).
- The snapshot behind `tehas top` is put together by the console (#846,
  `console top snapshot`, console/src/snapshot.rs): the factory, queue,
  cycle, units, energy and console sections, with the same JSON. `lib/top.sh`
  keeps the wait between two readings of the host and the frame, and loses
  156 lines. Without the console `tehas top` and `tehasbot top-publish` say to
  run `install.sh` instead of drawing a frame without a host.

- `bootstrap.sh user` no longer stops in silence when pi-rukas re-points a tag
  (#793). The clone of pi-rukas is a copy of upstream, so its fetch takes the
  tags by force; a fetch or a checkout that fails names the step and gives
  git's own words. `scripts/tag-release.sh` and `scripts/tag-deploy.sh` fetch
  the remote's tags the same way, which is what let tehas's own tags be re-made
  after the history rewrite.

- The host section of `tehas top` is read and computed by the console
  (#844, `console top reading|host`, console/src/top.rs) instead of bash, awk and
  jq in `lib/top.sh`, which loses 176 lines. Same figures, same JSON. Without
  the console the section is `null`.

- The preview notice in a pull request's description is written by the
  console (#841). The record, the read of the description, the decision
  whether the block at the top is the bot's and the write move from bash to
  `console/src/notice.rs`; `libexec/preview` loses 310 lines. A host without
  the console builds no previews (78) and says to run `install.sh`.

- `TEHAS_DISPATCHER=rust` in the instance settings makes libexec/dispatch
  hand each poll to `tehas-dispatch poll` (#254, part 4c). The default stays
  `bash`. A Rust poll first settles the writes a poll before it left open in
  the action journal, from what GitHub says now, and never repeats one. See
  "The dispatcher in Rust" in the operating page for how it differs.
- The Rust dispatcher reads an issue's label events on their own when
  GitHub's page of the queue left them out (#254). GitHub answers a large page
  with empty timelines and no error; read as given, an allowed account's
  label had nobody behind it, and the poll took it off. Found by the shadow
  on tehas-tehas before any host ran the Rust poll.
- `tehasbot review` runs its container from Rust (#829): the console reads
  the range, checks the image's inputs, bounds the run and writes the record.
  `libexec/review` keeps the sandbox and loses 155 lines. The wait on the
  `docker run` client is now bounded too (#774). A host without the console
  reviews nothing (78) instead of keeping the logs unmasked.

### Adopter action

- `tehasbot review`, the preview notice and `tehas top` now run from the
  console: without it they stop and say to run `install.sh` (#829, #841,
  #846). A host installed with `install.sh` has the console; one that copies
  files by hand must install it.

## v0.14.2 (2026-10-26)

### Changes

- The improvement loop never files in the product repository (#820). Its
  findings are model-written from what cycles saw, so they go to a repository
  of their own where a person triages them. Loading stops with exit 78 when
  `TEHAS_IMPROVE_REPO` or `TEHAS_IMPROVE_RUKAS_REPO` names `TEHAS_REPO`.
- The conflict refresh takes a handed-off pull request, draft or not (#817).
  `tehas:question` no longer drops it, and the refresh's start takes
  `tehas:question` off the issue with `needs-human-attention`.
- The `gh` shim counts a GraphQL query as a read, not a write (#792): only a
  `mutation` is logged in `state/github-writes.log`, so the `poll` line of
  `tehas status` no longer shows a poll's reads as writes.
- The cycle's shadow (#256, part 2): while `state/cycle-shadow.on` is there,
  `tehas-cycle` decides each cycle's report beside `tehasbot cycle` from the
  same files and its own GitHub reads, and logs what differs from the bash's
  writes, park and end to `logs/cycle-shadow.log`. A report that differed is
  kept in `state/cycle-shadow/`. install.sh builds and installs
  `libexec/tehas-cycle`, and a release carries it. It acts on nothing.
- install.sh rebuilds `tehas-dispatch` when `console/core` changes, which it
  uses since the question comments' text moved there.
- libexec/cycle no longer has a check that a progress file is newer than the
  cycle's lock: it compared with a file named by a number and never held.
- `tehas-cycle report <facts.json>` decides a cycle's report in Rust (#256,
  part 1): from what the cycle left and GitHub's answers it says what
  libexec/cycle does, its warnings, label changes, comments and park question,
  the end and the park on record, the analytics and the improvement record.
  Its 265 fixture cases are the reports of the bash cycle tests, traced. It
  writes nothing, and nothing calls it yet. The question comments' text
  (q_clean, q_render) is now in `console/core`, shared with the dispatcher.
- `tehas-dispatch poll [--dry-run]` runs one poll of the queue in Rust
  (#254, part 4a): the dispatcher's lock and its hang warning, the checks
  before any call, the snapshot and its decision, live/demand.json, health,
  live/dispatch.json, the unused locks swept, the actions in the order of the
  poll's lines, and the end of every poll that held the lock (tidy, its cost
  and the analytics). Nothing chooses it yet: libexec/dispatch still polls.
- The Rust poll passes the gates of a start as the bash poll does (#254,
  part 4b): systemd's answer for the cycle's unit, the code index (left alone
  while a cycle runs, waited for while it is refreshed, refreshed first when
  it is due), the checkout's refresh before a start or a planning turn, and
  the low gate's run. Nothing chooses it yet.
- The poll's cost is on the factory API (#745, part 3 of #734): `tehas api
  --json` carries `poll`, the last poll's wall and CPU time, its `gh` calls,
  its writes by kind, its starts and its age in whole minutes, beside the
  polls, CPU time and writes of the last hour, so a program that keeps a copy
  of them can add the cost of many hosts up. `store poll-show --api --now
  <unix>` shapes them, and `tehas api` prints the store's own words for them
  on a `poll` line of its plain output. A store that cannot answer is
  `"poll": null`, not a failed command. A new test pins what a poll that
  starts nothing may cost: 0 writes and fewer processes than a ceiling written
  in the test, counted on a host with 500 lock files, 50 shipped issues and 5
  blocked ones, so a change that raises the cost of an idle poll has to change
  the test.
- The dispatcher in Rust can end a planning turn (#254, part 3a): it
  collects the turn's exit status, posts its question as the bash poll writes
  it, replaces the issue a refine filed for, and ends a session that was cut
  off, lost or closed. The state store's journal takes three more kinds of
  write: `issue-edit`, `sub-issue-add` and `issue-close`. Nothing calls it
  yet.
- The dispatcher in Rust can start a planning turn (#254, part 3b): a first
  turn's brief and its session on record, a next turn's answer, the issue
  marked planning before the turn's unit starts, and the three spends of a
  park's retry. Nothing calls it yet.
- The fixer's old names are no longer read (#799). A `TEHAS_FIXER_*`
  setting stops every command with 78 and names its `TEHAS_MILLWRIGHT_*`
  name. The dispatcher no longer counts the marker `tehas:fixer` or the
  label `tehas:fixer-escalated`, `tehas labels` no longer makes that label,
  and `store plan-answer` no longer takes `--fixer`. Records written as
  `how: "fixer"` still count as the millwright's, and `tehas api` still lists
  `fixer-grant` and `fixer`, as API version 1 removes no field.

### Adopter action

- Set `TEHAS_IMPROVE_REPO` (and `TEHAS_IMPROVE_RUKAS_REPO`, if set) to a
  repository other than `TEHAS_REPO` before updating, for example a private
  backlog, and give the bot's account write access to its issues.
- Rename `TEHAS_FIXER_LOGIN`, `TEHAS_FIXER_MAX_RETRIES` and
  `TEHAS_FIXER_MAX_PLAN_ANSWERS` in `instance.env` to `TEHAS_MILLWRIGHT_*`
  before updating. A millwright's program must write
  `<!-- tehas:millwright ... -->` and `tehas:millwright-escalated`. The label
  `tehas:fixer-escalated` may be deleted from the product repository.

## v0.14.1 (2026-10-26)

### Changes

- Each poll's cost record says how many cycles it started (#786), and
  `store poll-idle --since <seconds>` gives the median CPU, wall time and
  writes of the polls that started none, for the health check's budget. The
  state store moves to schema 8, which adds the column `poll_cost.starts`;
  the install migrates it and keeps a backup. A poll of an older tehas has no
  answer there, which is not counted as idle.
- The query `tehas status` and `tehas tidy` send for shipped work had one
  closing brace too many since v0.14.0 (#731), so GitHub refused it: status
  wrote no snapshot of shipped work and tidy added no `tehas:shipped`. The
  brace is gone, and `test/shipped_test.sh` checks that the query's brackets
  balance, since the tests stub GitHub.
- The dispatcher in Rust can start cycles (#254, part 2a): its approval on
  record with the comments, pull request comments and notes the bash poll
  gives it, the issue marked running before its unit starts, the wait for the
  start, and the undo when a start gives up. Nothing calls it yet: the bash
  poll still starts every cycle.
- The dispatcher in Rust can stop cycles (#254, part 2b): a cycle not heard
  from, decided from the state store's answer as the bash poll decides it, a
  cycle whose work is done, and the workspaces of issues unused for 7 days.
  Nothing calls it yet.

### Adopter action

- Drain before you install (`tehas drain`): the state store moves from schema
  7 to 8 (#786). After the update, `tehas limit clear`.

## v0.14.0 (2026-10-26)

### Changes

- The state store keeps the action journal (#254): `store poll-begin`,
  `journal-record`, `journal-attempt`, `journal-settle` and `journal-open`
  record what a poll means to write before it writes it, and how the write
  ended. A comment is recorded by its sum and length, not its text. `store
  prune` now also removes old rows of `polls`, never one an unsettled action
  names. Nothing calls the journal yet: the dispatcher in Rust that writes
  through it (`console/dispatch`, `apply`) is not used by the poll.
- The fixer is now the millwright (#676, first stage). Its settings are
  `TEHAS_MILLWRIGHT_LOGIN`, `TEHAS_MILLWRIGHT_MAX_RETRIES` and
  `TEHAS_MILLWRIGHT_MAX_PLAN_ANSWERS` (#688); the `TEHAS_FIXER_*` names still
  load, with a warning, until a later release removes them. `lib/fixer.sh` is
  `lib/millwright.sh` (#689), and analytics and the MCP server say
  `millwright` and still read records that say `fixer` (#687). The entries
  for #686, #690 and #691 below say what the store, the dispatcher and
  `tehas api` do with both names.
- A cycle's `/tmp` is half the container's memory ceiling, about 2.7 GiB on a
  5.35 GiB ceiling, in place of 8 GiB (#761). Files in a tmpfs are memory the
  container cannot get back, so a full `/tmp` used to end in the kernel killing
  the agents; now it gives "no space left on device". A container with no
  usable ceiling is not started.
- `tehas work` counts the memory kills that end a cycle (#762): once the
  container has ended, it also counts the kernel log's `oom-kill:` lines for
  the container's own cgroup, and keeps the larger of that and the cgroup's
  last count. Reading the kernel log needs the tehas user in
  `systemd-journal`; without it the count is the cgroup's, as before.
- The host's `gh` shim appends one line per GitHub write to
  `state/github-writes.log` (#650), and the container's `gh` shim tries a
  rate-limited call once more (#681).
- `tehas status` adds `tehas:shipped` only to a shipped issue that lacks it,
  not to every shipped issue on every poll (#731).
- A cycle's kept record keeps its `dispatch-slow` events, so a child that
  repeats itself shows as such (#723).
- `tehasbot review` runs pi-rukas `lens-review` on the default branch since
  the last reviewed commit (#507). It files nothing yet, and no timer runs it.
- `scripts/check-bash-lines.sh` names the files that grew, and how many lines
  to take out, when the bash is over its ceiling (#757).
- Tests: `test/sandbox_test.sh` no longer pins `libexec/work` line numbers
  (#738). The two slowest dispatch test files are split, and two timing cases
  count or bound what load cannot stretch, so the gate no longer times out on
  a loaded runner.
- Each poll records what it cost in the state store: its wall time, its CPU
  time, its own `gh` calls and the writes the host shim logged while it ran,
  by kind (#743). `tehas status` shows them on a `poll` line under the
  `factory` line, with the sums of the last hour, and `store poll-show` gives
  them as JSON. The state store moves to schema 7, which adds the table
  `poll_cost`; the install migrates it and keeps a backup.
- A poll's count of the running cycles no longer grows with the lock files of
  every issue the host ever ran (#732). The new state store verb `locks-held`
  tries every lock under `state/cycles` in one process; a held lock counts
  whether or not the store has the cycle on record. A probe of one lock no
  longer runs `true`, and the 7-day workspace sweep dates an issue's names
  with one `stat` in place of one `find` a name. On a dry-run poll over 1,002
  lock files, flock ran 4,009 times before and once after, for the poll's own
  lock, and `true` no longer runs at all.
- `tehas history` and `tehas export` give every line a cursor of its own,
  `<seconds>-<issue>-<place>`, as `1760700000-12-41`, and list the lines in the
  order the state store wrote them (#754). A program that keeps `next` no
  longer misses a line that was written after its read for the same second,
  and a cycle and a planning turn of one issue that ended in one second no
  longer share a cursor. A cursor of the old shape, `1760700000-12`, is still
  taken and read as before. The state store moves to schema 6, which numbers
  every line of history in one sequence; the install migrates it and keeps a
  backup.
- `tehasbot cycle` starts fewer processes at the end of a cycle: it reads the
  start, the result and the pull requests in one jq call each, and the marker
  files and words it filters without head, tr, dirname or date. The park
  marker, the improvement record and the comment cleaner filter text the same
  way. Nothing it decides changes. Four test files wait less: review_test,
  stop_test, top_view_test and top_frame_test.
- Loading the settings starts no subshell and no program but `nproc`: 2
  process starts a load instead of 17, about 14 ms instead of 44 ms. Every
  command and every test loads them.
- The state store's verbs take and write the millwright's names (#686). An
  `approval-record --how millwright` and the old `--how fixer` both write a row
  of `how` `millwright`, and `approval-current` answers `millwright_starts`
  beside the `fixer_starts` the shell still reads, both the same number. A
  `plan-answer` is marked by `--millwright` or the old `--fixer`, and
  `plan-show` gives `millwright` beside `fixer` in each answer, both the same
  mark. A `plan-note` of either `--kind millwright-refused` or the old
  `fixer-refused` is written as `millwright-refused`, and `plan-show` lists it
  under `millwright_refused` beside `fixer_refused`. `history-show --how
  millwright` keeps the rows of both words. An old imported record with `how:
  fixer`, `fixer_starts`, an answer's `fixer` or a `fixer_refused` list becomes
  rows under the new names. A record that names one of those fields twice, or
  gives it under both names with two different values, is held: the import says
  what the file named twice rather than keeping the value it read last. The old
  spellings are accepted until the shell's own readers move to the new ones, and
  no refusal of a verb names them.
- `tehas-dispatch.service` removes `state/dispatch.again` before the poll
  runs, so a poll that stops on bad settings no longer makes
  `tehas-dispatch.path` start polls until systemd fails it (#737).
  `tehasbot health` warns when a tehas unit has failed (`checks.units`), and
  `install.sh` resets the failed tehas units and starts a failed
  `tehas-dispatch.path` again.
- The factory writes the millwright's names and reads both (#690).
  `tehas labels` makes `tehas:millwright-escalated` beside
  `tehas:fixer-escalated`, and a start or a refresh treats the two alike: a
  start takes both off, either drops a refresh. A comment marked
  `<!-- tehas:millwright issue=<n> action=... -->` counts as one marked
  `<!-- tehas:fixer ... -->`, as a retry's context and as a planning answer,
  and a refused reply names the new marker. The dispatcher tells the store
  `--how millwright`, `--millwright` and `--kind millwright-refused`. The Rust
  dispatcher reads the same. The old label and marker are accepted until a
  later release drops them.
- `tehas api` names the millwright (#691). `--json` lists the feature
  `millwright-grant` beside `fixer-grant` and has the field `millwright` beside
  `fixer`, both the login or `null`. The old names stay until a release removes
  them. The text form prints `millwright` in place of `fixer`, with its labels
  two columns wider. The manual says "millwright" where it said "fixer", and
  "The fixer's grant" in `operating.md` is now "The millwright's grant"
  (`#the-millwrights-grant`).

- The dispatcher's shadow (#253): `tehas-dispatch`, the dispatcher's rules
  in Rust, decides beside every poll of `tehas-dispatch.service`, while
  `~/tehas/state/dispatch-shadow.on` is there, from its own
  snapshot (one GraphQL query of the open issues in pages of 100, the state
  store and the host) and adds one line a poll to `logs/dispatch-shadow.log`:
  whether it agrees with the bash poll, and the lines only one of them
  logged. It acts on nothing; the bash poll still does the work. It is off
  unless that file is there: when on, measured against this repository's
  queue, it adds about 9 s of wall time before each poll, 3 s of CPU and 20
  GitHub calls, all reads, about 10 GraphQL points, since it reads GitHub
  again rather than reusing the poll's reads, one call for each issue that
  asks a question. `install.sh` and the release
  build and install `libexec/tehas-dispatch`; a host without it polls as
  before.

### Adopter action

- None for the shadow: it is off until `touch ~/tehas/state/dispatch-shadow.on`.
- A program that reads `tehas history` or `tehas export` and checks the shape
  of a cursor must take the third number. One that only keeps `next` and
  passes it back needs no change.
- A program that reads the field `fixer` or the feature `fixer-grant` of
  `tehas api` moves to `millwright` and `millwright-grant` before a release
  removes the old names.
- Drain before you install (`tehas drain`): the state store moves from schema
  5 to 7 (#754, #743). The install migrates it and keeps a backup.
- After the update, run `tehas labels` to make `tehas:millwright-escalated`.
- Rename `TEHAS_FIXER_LOGIN`, `TEHAS_FIXER_MAX_RETRIES` and
  `TEHAS_FIXER_MAX_PLAN_ANSWERS` in the instance's settings to their
  `TEHAS_MILLWRIGHT_*` names. The old names load, with a warning, until a
  later release removes them.
- Optional: add the tehas user to `systemd-journal` so `tehas work` can count
  the memory kills at a container's end (#762).

## v0.13.0 (2026-10-25)

### Changes

- The files under `live/` that describe the cycles and the factory's health
  have one writer, the state store's `publish` (#252). `tehas work` records a
  heartbeat on the store every 10 seconds (`cycle-heartbeat`) in place of
  writing `live/cycles/<n>.json`, and the poll's stuck rule reads it. The
  store is schema 3 (`heartbeats.text`); `install.sh` migrates it. The shapes
  of the files are unchanged. `status.json`, `platform.json` and
  `energy.json` are written through temporary names of their own.
- `tehasbot clean` keeps the host's state in bounds (#257): it removes the
  logs of cycles, planning turns and index runs older than 7 days whether or
  not the improvement loop is on, makes a copy of the state store once a day
  (`store backup`, `state/backup/tehas-<YYYYMMDD>.db`, 7 kept) and removes
  rows older than 90 days (`store prune`). The poll's sweep removes the lock
  file of an issue nothing has used for 30 days (`store sweep-locks`).
  `tehasbot health` warns when the newest backup is missing or more than two
  days old (`checks.backup`). The manual has a restore procedure.
- The console, analytics, the MCP server and the store share one library,
  `console/core`: the mask, the clock and dates, the bounded file read and two
  argument grammars. A change there rebuilds all four programs.
- `store migrate` writes the backup's path as JSON. A path with a control
  character in it was written in a form no JSON reader takes.
- The bytes of a file attached to an issue are read by a new program,
  `libexec/attach` (`console/attach`), and no longer by the shell: the size,
  sha256, image type and text check of every fetched file, and the unpacking of
  a zip for a cycle and for the Protolab. The zip is read by its central
  directory instead of `zipinfo` and `unzip`. The rules and the reasons are as
  before. `lib/unzip.sh` is gone.
- `tehas:blocked` on its own now starts the issue once every issue its marker
  names is closed. It approves the start as `tehas:ready` does: only from an
  allowed labeller, and only while the text is the one it approved. The start
  takes `tehas:blocked` off. A lone `tehas:blocked` from the fixer still only
  holds the issue.
- The state store is schema 4 (#685). A cycle's start may say `millwright`
  beside `fixer`, a planning note `millwright-refused` beside `fixer-refused`,
  and `planning_answers.fixer` is named `millwright`. Every row is kept. The
  verbs still write and print the old words.
- A cycle that parks at explore as `underspecified` or `too-large` is refined
  once on its own, on the word of the account that started it
  (`host/docs/operating.md`, "Refined on its own"). The store lists such parks
  (`park-show --refine`) and spends each once (`park-retry`). The store is
  schema 5: `planning.auto` and `plan_history.auto` mark such a session, and
  `plan-begin` takes `--auto`. `tehas history` has `auto` on its turns.
- A refine that files ends the session: the filed issue says `Replaces #<n>`
  and is a sub-issue of the original, and the original says `Replaced by #<m>`
  and is closed with `tehas:replaced`, or kept open with `tehas:refined` when
  later parts remain. This holds for a `tehas:refine` a person applied too.
- The improvement loop uploads a cycle's log only as `console --mask` leaves
  it. A log the mask cannot read stays on the host, and the run says
  `not-masked`.
- A count setting of 10 digits or more, and a model role with no name
  (`PI_ENSEMBLE_MODEL_=`), stop the command with exit 78. They used to load.
- A retry tick held on one issue's image skips that issue; the rest of the
  poll goes on.

### Adopter action

- Drain before you install (`tehas drain`): a cycle started by the earlier
  `tehas work` writes `live/cycles/<n>.json` itself, which the publisher now
  owns. `install.sh` takes the store to schema 5. `tehas limit clear` lifts the drain
  after the install.
- `install.sh` builds and installs `libexec/attach` with the other programs. A
  host without it does not start a cycle given an issue's attachments, and its
  Protolab leaves zips out.
- Before updating, look at the open issues that carry `tehas:blocked` and no
  `tehas:ready`. One whose marker names only closed issues starts on the first
  poll after the update. Name an open blocker in a new marker comment, or take
  the label off, for any that should keep waiting.
- Run `tehas labels` to update the description of `tehas:blocked` and to make
  `tehas:replaced` and `tehas:refined`.

## v0.12.0 (2026-10-24)

### Changes

- The state store's schema is version 2. `install.sh` migrates a version 1
  `state/tehas.db` in place, after its backup, and keeps every row: the step
  only adds columns and one table. The store gains the verbs `history-show`,
  `park-told` and `plan-note`, and `approval-record --input-file` and
  `plan-answer --text-file`.
- The analytics program no longer reads a cycle's history, approval, settings
  and commit files, or a planning record, itself: `analytics run` and
  `analytics plan` take them as facts in a file their caller writes
  (`--facts <file>`). The rows are the same. The file is
  `tmp/analytics-facts.*`; `tehasbot clean` removes one a killed call left.
- A cycle's records are in the state store, no longer files of
  `state/cycles/`: the approval the dispatcher records before the label (in
  place of `<n>.approved.json`), the cycle's start and its account (`.taken`,
  `.by`, `.requeued`, `.rukas`), the image and settings `tehas work` saw as the
  container started (`.image`, `.settings`), the end with its branch (`.branch`)
  and one line of history per end (`<n>.history.jsonl`). An approval starts one
  cycle. A cycle started by `tehas-cycle@.service` needs the dispatcher's
  approval and exits 77 without one, 75 when the store stays busy and 78 when
  it cannot be used, before any label or comment; one typed by hand is on
  record as `hand`. `tehas work` exits 4 when the approval of its start cannot
  be read, and never takes that for a run by hand. `tehas stop` ends the record
  of a cycle killed outright. `tehas dispatch`, `tehasbot cycle`, `tehas stop`,
  `tehas history` and `tehas export` exit 78 when the store is not installed.
  `tehas history` lists the cycles from the store.
- `host/systemd/tehas-cycle@.service` sets `TEHAS_CYCLE_FROM=unit`.
- A park and its question are in the state store, no longer
  `state/cycles/<n>.park` and `state/park-<n>.id`. `tehasbot cycle` puts the
  park on record before it posts, and asks no question (the plain comment,
  no `tehas:question`) when the store does not take it. A tick counts only in
  the question of the issue's current park; a store that cannot be read skips
  the issue for that poll, and never unticks. A start takes the park's
  question off the record and spends its one retry after an outage before the
  issue is marked, and puts the question back when the mark fails. The retry
  after an outage is owed only to a cycle started on an approval, rests on the
  account that started it, and is spent by `tehas stop`; a cycle started by
  hand says it waits for a person. The hold of a relabelled start on an
  unchanged body is told once per park through the store.
- The poll keeps a stuck cycle's episode and its asks to stop in the state
  store, no longer in `state/cycles/<n>.quiet`. The timing and the log lines
  are as before. When the store is busy and cannot record the episode, the
  poll asks nothing on that poll and says so; a store that cannot be used ends
  the poll with exit 78. A cycle whose record has ended, or that has none, is
  not stopped by the poll, which says so on every poll for a person. A dry run
  says what the poll would do about each quiet cycle. `tehas stop` no longer
  removes a `.quiet` file.
- A planning session is in the state store, no longer `state/plan-<n>.json`
  with its `.brief`, `.answer` and `.turn`: the session, its brief, each
  answer with its text, the issues it filed, its open question, the comments
  the poll spoke about once, and one line of history per turn (in place of
  `state/cycles/plan-<n>.history.jsonl`). Each change is one write. What the
  runner carries between turns moves out of `state/` to
  `work/<name>-plan-<n>.keep`, beside the workspace; `.out`, `.rc` and `.lock`
  keep their names. A turn's end the store would not take keeps the turn's
  exit status, and the next poll posts it once. A session pi-rukas lost ends
  with the outcome `lost`. An answer that begins a turn answers its question on
  record, so a second tick in it runs nothing. The poll reads the open
  sessions once: an issue with one open starts no cycle, no refresh and no
  outage retry; a list that cannot be read ends the poll (1 when busy, 78 when
  the store cannot be used). `tehas history` lists the planning turns from the
  store, with `started` and `status`, which it left out before, and `label` on
  every line. `tehas export`'s `plan.json` is the session as the store has it
  (`plan-show`), a new shape. `tehasbot health` exits 1 or 78, writing nothing,
  when the store cannot list the sessions.
- `install.sh` imports the records an older tehas kept as files under
  `state/` (the cycle's, the park question ids, the planning sessions) into the
  store with `store import`, and moves each file to
  `state/imported-<YYYYMMDD>/` once its rows read back. Nothing is deleted.
  It holds `state/dispatch.lock` from before its first copy until after the
  import, and stops before the first copy, installing nothing, while a cycle or
  planning turn runs and such files are there, or when a file cannot be
  imported. Each `state/plan-<n>.json.keep` moves to
  `$TEHAS_WORK_DIR-plan-<n>.keep`.
- `install.sh` no longer leaves the commands of the earlier layout for a later
  run while a poll holds the dispatcher's lock: it waits for the lock instead,
  up to `TEHAS_DISPATCH_LOCK_WAIT` seconds (900 by default).
- A poll that finds a record file of an older tehas in `state/` (one the
  import did not take, or one a cycle that ran the old code across the update
  left) stops with exit 78 before it calls GitHub, and logs `ERROR: records of
  an older tehas at <path>; run install.sh again`. `install.sh` run again
  imports it.
- `tehas status --json` has a JSON Schema, `api/status.schema.json`, and two
  samples the tests make from the code, so a program can test against what
  tehas prints. The factory API page now lists `room.refreshes`, and says that
  `room.cycles` and `room.maxAwaiting` can be below 0. The object is unchanged.

### Adopter action

- Before updating, drain: `tehas drain --wait 3600`, and let planning turns
  end. `install.sh` refuses while a cycle or planning turn runs and old records
  are there. After the update, `tehas limit clear`. Remove
  `~/tehas/state/imported-<YYYYMMDD>/` once satisfied. If the poll logs
  `records of an older tehas`, run `install.sh` again.
- A cycle or poll that was running keeps the commands it started with, and
  those call `analytics run` and `analytics plan` without `--facts`: the new
  program refuses that with exit 64 (`WARN analytics run: exit 64` in the
  cycle's log), so that run or planning turn is missing from the analytics
  report. Nothing else about the run changes.
- Run `install.sh` with its units step, so the cycle unit sets
  `TEHAS_CYCLE_FROM=unit`; a unit file not refreshed is still known by
  systemd's `INVOCATION_ID`.

## v0.11.1 (2026-10-24)

The first published release of v0.11. The v0.11.0 tag has no release: its
build failed on the aarch64 tarball. This release is v0.11.0 without it; see
v0.11.0 below for what changed since v0.10.6.

### Changes

- A release has only the `linux-x86_64` tarball again. The aarch64 cross
  build could not link, and no aarch64 host can run tehas yet.

### Adopter action

- As for v0.11.0.

## v0.11.0 (2026-10-24)

From the default branch. It carries the GitHub App work of v0.10.6 and the
state store, which nothing reads yet. The rest of epic #244 comes in a later
release.

### Changes

- A cycle's container may use every CPU of the host but one, not a fixed
  share. `--cpu-shares` splits them when several gates run at once. A
  resource change of the container: its mounts, environment, memory and pids
  limits do not change.
- The conflict check runs every `TEHAS_REFRESH_EVERY` minutes (1 to 1440,
  default 10). `tehas-refresh.timer` fires every minute and `tehasbot
  refresh` returns at once when its last run is younger than that.
- Refreshes run in their own lane of `TEHAS_REFRESH_SLOTS` (0 to 8, default
  1) and no longer count against `TEHAS_TICKET_CONCURRENCY`. The lane keeps
  a slice slot, so a 4-slot host runs 3 cycles and 1 refresh. `0` keeps the
  old sharing.
- The conflict check also refreshes a pull request handed off with
  `needs-human-attention`, and the refresh clears the handoff.
- `tehas tidy` adds `tehas:shipped` when a merged pull request closed the
  issue, not only for the newest closed issues.
- When free disk falls under `TEHAS_CLEAN_MIN_FREE` (default 30g), `tehasbot
  clean` removes kept workspaces' build output and Docker's build cache at
  once instead of waiting for their age.
- A cycle ended by an abort gets an account in its `err.txt`, as a cycle
  ended at a cap does, instead of an empty file.
- The installer and `tehas update` fetch the release asset for the machine's
  architecture (`uname -m`), and stop before downloading on one they do not
  know.
- `tehas setup` takes a GitHub App in place of a token: `--app-id`,
  `--app-installation` and `--app-key-file`, all three or none. It checks the
  app's permissions and that it reaches the repository before it writes
  anything, then installs the key and writes the three settings.
- Fewer processes per command, for the same results. Loading the settings
  checks each value in the shell, the commands read the clock from the shell,
  and `install.sh` leaves the record of steps owed as it is when a copy adds
  nothing to it. The tests of `install.sh`, the status, the update, planning
  and the cycle record fork 15 to 44% fewer processes.
- `install.sh` builds and installs the state store, `~/tehas/libexec/store`,
  and gives it its database: `store init` makes `~/tehas/state/tehas.db` when
  there is none, and every later install runs `store migrate`, which first
  copies the database into `state/backup/`. `state/` is kept mode 700. A
  store that fails stops the install with exit 1. Nothing reads the database
  yet.
- A release carries the store and a `COMMIT` file with the commit it was
  built from. `install.sh` refuses a tree whose commit it cannot read.
- `tehasbot top --every` reads the clock from bash instead of starting
  `date` between snapshots. A `date` stopped mid-write printed "Broken pipe"
  into the unit's log, and made a test fail now and then.
- The store has the verbs for the cycle, park, question, approval and
  planning records (`store cycle-start`, `park`, `plan-begin` and the rest).
  Nothing calls them yet; the shell commands move to them in later releases.
- The store waits its turn under load: a writer asks for the lock every
  millisecond for up to 5 s, and a reader waits up to 1 s. Tests prove it
  under 8 writers and 8 readers, and with a writer killed mid-transaction.
- `tehas update --pending` runs the install steps an update recorded, for a
  host whose platform checkout cannot move.
- `install.sh` records `tehas labels` as an update step when the labels
  program changes.
- A fresh cycle does not start on an issue whose last cycle parked on the
  same issue text.
- The improvement loop can skip findings about pi-rukas
  (`TEHAS_IMPROVE_RUKAS_SKIP`).
- The name lint checks file names too, and reads them NUL-separated.

### Adopter action

- None. The first install after this release makes the database. Old copies
  in `~/tehas/state/backup/` are not removed; remove them by hand when there
  are too many.
- With `TEHAS_REFRESH_CONFLICTS` on, the refresh lane takes one cycle slot
  from new cycles. Set `TEHAS_REFRESH_SLOTS=0` to keep the old sharing.

## v0.10.6 (2026-10-24)

A patch release from v0.10.5, not from the default branch: it carries the
GitHub App work (#639) and nothing of epic #244.

### Changes

- A factory can act as a GitHub App instead of a machine user.
  `TEHAS_GITHUB_APP_ID`, `TEHAS_GITHUB_APP_INSTALLATION` and `TEHAS_BOT_LOGIN`
  name it, all three or none; the key is `~/.config/tehas/github-app.pem`.
  `tehasbot github-token` makes and keeps its one-hour installation token, and
  `--check` says whether it reaches the repository.
- With an app named, the host's `gh` and git act as the app through
  `~/tehas/shim/gh`, a user `GH_TOKEN` is dropped, and the dispatcher, the
  refresh and the Protolab take the bot's login from `TEHAS_BOT_LOGIN`.
- A cycle's container reads the app's token from `~/tehas/state/github`
  (read-only, never the key) through the image's own `gh`, and `tehas work`
  keeps the token fresh while the cycle runs. A security change: the container
  is given one more read-only directory.

### Adopter action

- None for a factory that keeps its machine user: without the three settings
  nothing changes. The sandbox image is rebuilt by the update.
- To move to an app: make one as `docs/specs/2026-10-24-github-app.md` says
  (under "For adopters"), put its key at `~/.config/tehas/github-app.pem` with
  mode 600, add the three settings to the instance, set git's `user.name` and
  `user.email` for the tehas user to the app's (`<slug>[bot]` and
  `<id>+<slug>[bot]@users.noreply.github.com`), and run
  `tehasbot github-token --check`.

## v0.10.5 (2026-10-23)

### Changes

- The dispatcher starts no cycle while the disk of `~/tehas`, or the one
  Docker keeps its images on, has less than `TEHAS_CYCLE_MIN_FREE` free (10g
  by default). Running cycles and planning turns are not held.
- `tehas stop` leaves a marker, and the cycle's record names who stopped it
  and when.
- The workspace sweep also removes what a cycle left outside its workspace:
  the agents' transcripts, the console file and the planning session's
  transcripts of that issue, on the same 7 day rule.
- A second `tehas update` waits for a running one, `TEHAS_UPDATE_LOCK_WAIT`
  seconds (10 by default), before it says another update is running.
- `tehasbot clean` prints what it logs, so a timer run's output is in
  `journalctl --user -u tehas-clean` too. Each line was written to
  `clean.log` twice.
- The front page's Shipped figure counts every closed issue with
  `tehas:shipped`, not the fifty newest.
- `tehas_headless_mode` answers `error` for an answer it cannot read, never
  `polyfill`.
- The console's state store backs itself up before it migrates.
- `install.sh` starts fewer processes for each file it copies, so an install
  or `tehas update` takes about half the time it did. What it installs and the
  follow-ups it records are unchanged.

### Adopter action

- A host with less than 10 GiB free starts no new cycle after the update. Free
  space, or set `TEHAS_CYCLE_MIN_FREE` in the instance's `instance.env`.

## v0.10.4 (2026-10-23)

### Changes

- `tehasbot clean` lists the base image's repository and the sandbox image in
  two calls of `docker image ls`, which takes at most one name. In v0.10.3 it
  asked both in one call, docker refused, and the clean ended with exit 1
  having removed no old base image.
- The head of the default branch has a preview of its own at
  `uat-main.<domain>`, built from its `preview/Dockerfile` like a pull
  request's and listed first under Previews as `main`. It does not count
  against `TEHAS_PREVIEW_MAX` and nothing removes it.
- `tehas dev` keeps a session's cargo build output in
  `~/tehas/dev/<name>.state/target`, so a later session of the same clone does
  not rebuild from scratch. The cleaner does not touch it.
- `install.sh` installs every `lib/polyfill-*.sh` into `~/tehas/lib/`.
- A sandbox rebuild is asked for only when `versions.env` changes in a line
  the image build reads, not for any change to the file.
- `tehas update --check` on a host installed from a checkout lists the
  releases since the newest tag at or before the checkout's HEAD.
- `tehas api` reports the release tag of a release install, where it said no
  release.
- The console's state store has its first schema and migrations. Nothing reads
  it yet.
- `tehas update` prints `later: <checkout>/bootstrap.sh user` when the sandbox
  image was built on a pi-rukas commit the host's clone is not on, even when
  `versions.env` did not change. Until then `install.sh --check` fails on
  pi-rukas.
- When a test file fails, the gate's summary line names the first failing case
  as well as the file.

### Adopter action

- If `tehas update` prints the `bootstrap.sh user` line, run it as the tehas
  user. A host that followed pi-rukas to a new release since its last
  bootstrap needs it once.
- A proxy in front of the edge router has to pass the name `uat-main` as well
  as `uat-<pr>`. Without a `preview/Dockerfile` on the default branch nothing
  is built.
- After `tehas update`, the first clean removes the old base images v0.10.3
  left behind.

## v0.10.3 (2026-10-22)

### Changes

- `tehasbot clean` removes every old `sha-` tag of the base image's
  repository, not only the one the pin names, so each `tehas update` no longer
  leaves another base image behind. The current base, a base a container was
  made from and a base a kept sandbox tag stands on are kept.
- A `tehas:refine` planning turn is told that the issue it discusses is the
  one its plan replaces, so it no longer parks itself at its first turn as a
  duplicate.
- `tehas update` gives its lock only to `install.sh`. A child that outlived the
  update kept the lock, and the next update said another update was running.

### Adopter action

- None. The first `tehasbot clean` after the update removes the old base
  images that earlier updates left behind, several GB each.

## v0.10.2 (2026-10-22)

### Changes

- `tehas check-product --sandbox` runs the gates on a work branch one empty
  commit past the default branch, as a cycle's gate runs on its own branch. A
  gate that refuses to certify a diff of HEAD against itself, such as a
  file-size ratchet, no longer fails `tehas setup` at the default branch's tip.
- An entry of a zip linked in an issue reaches a cycle as an image only when
  both its bytes and its extension say it is one. A file named `x.html` that
  holds PNG bytes is given as the HTML file it is named.
- `tehas:refine` and `tehas:plan` start a planning session on a parked issue,
  one that carries `tehas:question`, as `tehas:ready` starts a cycle on one.
  The planning queue dropped such an issue without a word.
- The MCP server's tests wait for the log lines they check, so they no longer
  fail now and then on a loaded machine.

### Adopter action

- Run `tehas update` on a host whose `tehas setup` stopped at the sandbox step
  with "compared nothing" or another complaint of a gate about its base, then
  `tehas setup` again.

## v0.10.1 (2026-10-22)

### Changes

- `tehas analytics report` says how issues of each size fare: the starts
  measured in the window from `state/sizes.jsonl`, in the buckets 1-2, 3-4 and
  5+ named files, with how many of each shipped and their median lead time, so
  the threshold of `TEHAS_SIZE_MAX_FILES` can be set from outcomes.
- Both state ledgers the report reads are now bounded the same way, and both
  writers trim: `state/refined.jsonl` keeps its last 500 lines as
  `state/sizes.jsonl` does, the readers take a plain file of at most 1 MiB, and
  a stamp of a year past 2100 is refused before it can overflow the date
  arithmetic.
- `tehas status` writes `live/status.json` on a repository with many issues.
  The list of every issue went to `jq` as one argument, which Linux caps at
  128 KiB, so `jq` failed unseen and the status said the dispatcher had written
  no snapshot. The lists now go in as files, and a snapshot that cannot be
  written says why on standard error. The health file reads a big snapshot,
  and the protolab long comment threads and many tickets, the same way.
- `tehas check-product --sandbox` clones the product as a cycle's workspace is
  made: the default branch checked out, with `origin/<default branch>` and
  `origin/HEAD` set. A gate that diffs against `origin/main` no longer fails
  `tehas setup` for want of a base.
- `tehas status` says a release is out only when the newest is greater than
  the one installed. A cached newest older than the host's release is dropped,
  and the next poll asks GitHub again.
- Every sandbox container (a cycle, a planning turn, a dev session, the push
  check) has a `/tmp` that is a size-bounded tmpfs, so a runaway log ends that
  container at its memory ceiling instead of filling the host's disk.
- The gate, `scripts/verify.sh`, needs cargo and runs the tests of the whole
  workspace. The front page's node tests run where node is installed.

### Adopter action

- Run `tehas update` on a host that shows "No queue snapshot yet" with a long
  issue list, or whose `tehas setup` failed at the sandbox step on a base
  branch.

## v0.10.0 (2026-10-22)

### Changes

- The cleaner removes images too: the sandbox image's dated tags older than
  `TEHAS_CLEAN_AFTER` hours, keeping the newest and any a container or the
  `uid` tag holds, and the pulled base image of that age, by its own name. No
  volume is removed, no image a container was made from, and no preview image.
- A zip linked in an issue reaches the cycle with `TEHAS_WORK_ZIPS=1`, which
  needs `TEHAS_WORK_IMAGES=1` or `TEHAS_WORK_FILES=1`: at most 2 archives of
  4 MB each, every file in them checked as a linked file is.
- With `TEHAS_SIZE_MAX_FILES` set, the dispatcher holds a `tehas:ready` issue
  whose approved body names more files than that: the label comes off,
  `needs-human-attention` goes on, one comment says why. Unset, nothing changes.
- A cycle's start records the size of its approved body in
  `~/tehas/state/sizes.jsonl`; `TEHAS_SIZE_MAX_BYTES` and
  `TEHAS_SIZE_MAX_LINES` bound the measure. Nothing reads the ledger yet.
- `tehas setup` gives the host's git the gh credential helper for github.com,
  so a private product is reachable by plain git.
- `install.sh` builds the programs with cargo `--offline` first and fetches
  only when a crate is missing from the cache.
- The MCP server's live-file tools (`factory_status`, `factory_issues`,
  `factory_endings`, `factory_console`, `factory_stats`) describe their output
  and every input in `tools/list`.
- The analytics program opens a new database safely from several processes at
  once.
- The console, the analytics program and the MCP server are one cargo
  workspace.
- tehas can carry a pi-rukas feature that has no release yet as a polyfill,
  `lib/polyfill-<feature>.sh`, used only while the sandbox image's
  `--capabilities` lacks the feature. The tag script removes a polyfill the
  release's pi-rukas no longer needs, in a pull request of its own. None is
  carried yet.
- A cycle whose runner never came up ends with its own cap,
  `runner-never-started`, naming the container's exit status.
- On a host that runs a release, `tehas status` names the installed release
  and whether a newer one is published, instead of the platform checkout.

### Adopter action

- The cleaner now removes old sandbox tags and the pulled base image. A host
  that disabled `tehas-clean.timer` while waiting for this can enable it
  again: `systemctl --user enable --now tehas-clean.timer`. A dated tag older
  than `TEHAS_CLEAN_AFTER` hours (24 by default) is no longer there to roll
  back to; the `release-<version>` tags stay.
- `TEHAS_WORK_ZIPS`, `TEHAS_SIZE_MAX_FILES`, `TEHAS_SIZE_MAX_BYTES` and
  `TEHAS_SIZE_MAX_LINES` are new optional settings; see
  `instances/example/optional.env` and the manual. Nothing changes until set.

## v0.9.0 (2026-10-21)

### Changes

- tehas is installed from a release: a signed tarball (SHA256 and minisign)
  published on GitHub for each tag, unpacked side by side under
  `~/tehas/versions/<version>` with `~/tehas/current` pointing at one.
- `tehas update` installs releases: `--check` shows the installed and newest
  version and the notes between them, `--to vX.Y.Z` pins or rolls back.
- pi-rukas follows the newest tag of a major version, `PI_RUKAS_FOLLOW=release:0`
  before 1.0, so a new pi-rukas arrives with `tehas update`. An instance may set
  `PI_RUKAS_FOLLOW` itself, down to one commit.
- One root command prepares a host, `tehas setup` writes the instance, and
  `tehas check-product` and `tehas init-product` check and scaffold the
  product's files.
- The instance names the session model once, in `instance.env`. Its
  `settings.json` is optional, and a `models.json` entry needs only `id`,
  `baseUrl`, `api` and `apiKey`. A product's `.pi/settings.json` is optional.
- A first install puts the `env.sh` line in `~/.bashrc`, makes the labels and
  enables the core units. A cycle's clone keeps pi-rukas's state files out of
  git by `.git/info/exclude`.
- The MCP server shows a key holder the sessions of the last 30 days, why they
  failed and their masked logs (`factory_failures`, `factory_sessions`,
  `factory_session`, `factory_log`), and its handshake says which tools to call.
- `tehas:refine` is counted: how much it is used and what became of its issues.
  A refined issue's title starts with its conventional-commit type.
- A beesknees26 theme for the front page.
- The gate does not run a fork's pull request on the self-hosted runner.

### Adopter action

- A host installed from a git checkout keeps working from it. To move it to
  releases, follow "Move a checkout host to releases" in the manual
  (`host/docs/host.md`); until then `tehas update` updates the checkout as
  before.
- Read the new settings in `instances/example/` and compare your instance
  with them; `install.sh --check` names any that are missing.
- An MCP key now reads 30 days of sessions and their logs, not only what the
  dashboard shows. On a factory that works on a private repository that
  includes code, issue text and model output: check who holds a key.
