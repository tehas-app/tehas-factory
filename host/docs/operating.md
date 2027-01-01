---
title: Operating
description: "Running a tehas factory day to day: writing an issue, labels, review, pause and retry."
---

# Operating tehas

Everything on this page is done in GitHub unless a command is shown. Commands
run on the host as the tehas user (in the example, `ssh boss@tehas-tehas`).

## Ideas: before the factory

Optional. An open issue that carries none of tehas's queue labels
(`tehas:ready`, `tehas:plan`, `tehas:running` and the others of the
[line](#3-what-happens-next)) is an idea: it is not in line yet. Work on it can
happen anywhere, with other tools and systems, for as long as it takes.
tehas does not act on it, and the dashboard lists it nowhere.

This version has no Protolab: the site that kept a page of the files
attached to each prototype is parked, to come back as a plugin. tehas 2.0
removed the `tehas:prototype` label: `tehas labels` no longer makes it, and
nothing reads it where a repository still has it.

An idea goes to the factory when it is ready for implementation, which
means:

- the issue body has a good description, written as in step 1 below,
- reference images are attached where they help: png, jpg, webp or gif, which
  a cycle is given with `TEHAS_WORK_IMAGES=on`. Any other file is left out, so
  what it shows goes into the text of the issue,
- no line of it says a file goes there. A body left with `SCREENSHOT GOES
  HERE`, or `IMAGE_GOES_HERE`, where the picture should be, is a handover that
  stopped short: the dispatcher holds such an issue and says so in one line of
  `logs/dispatch.log` rather than spend a cycle on something no container was
  given. Attach the image, or write out what it shows, and then label.
- someone applies `tehas:ready`, as in step 2.

## Attachments

What is attached to an issue reaches two parts of tehas, each by its own
rule. A cycle works from words first: anything it must know is safest in the
issue text.

| What                                        | A cycle | A planning session |
| ------------------------------------------- | ------- | ------------------ |
| The issue's title and body                  | Read | Read, at the start |
| Comments on the issue                       | Not given, except on a retry with comments (below) | Replies by an allowed account to its question, as answers |
| A png, jpg, webp or gif linked in the body  | Fetched and mounted with `TEHAS_WORK_IMAGES=on`; shown to explore and plan when the sandbox image says its pi-rukas reads them | The same |
| The same image linked in a comment          | Not given | When a reply to its question links it |
| The text of comments, on a retry with comments | `comments.json` beside the images, when `retry` (`Retry with the issue and all its comments`) was answered: what allowed accounts that may write said on the issue and its pull requests up to the answer. Read by the sandbox image's pi-rukas or its polyfill | Not given |
| md, txt, csv, json, yaml, log, html, css or js linked in the body | Not given | Not given |
| svg, avif, a video                          | Not given | Not given |
| A zip                                       | Not given | Not given |
| Any other file, such as a pdf               | Not given | Not given |

The rules behind each column:

- **A cycle** is given the issue's title and body. With
  `TEHAS_WORK_IMAGES=on` [tehas work](/tools-work#tehas-work) also fetches the
  images the body links, at most 8 and 10 MB, and mounts them read-only in
  the cycle's container with a manifest. They are taken when an allowed
  account labelled the issue, whoever opened it, or when an owner, member or
  collaborator opened it. The dispatcher records at the start what the label
  approved, and `tehas work` fetches only those links. Whether the explore
  and plan steps are shown the images is what the sandbox image's own label
  `tehas.rukas.images` answers. Upstream pi-rukas merged the reader on
  2026-10-14, and the host follows its main, so an image built since then
  says yes. One that says no holds every issue whose text links an
  attachment while the setting stands; the other issues start. The steps
  after plan read the plan, not the pictures. Images described in words,
  text files, zips and the attachments of comments left core in 2.0; they
  return as a plugin.
- **A planning session** is given the same images by the same
  rules, once at its start, and is shown the images when the same label says
  so. A reply to its question can carry more. See
  [Planning on an issue](#planning-on-an-issue).

So for a picture, write the words too: name the element by its selector and
its visible title, and say where in it the thing goes.

And when the picture is not there yet, do not leave its place marked. A body
that says `SCREENSHOT GOES HERE`, or `IMAGE_GOES_HERE`, while its text links no
attachment at all is held by the dispatcher: the same line of
`logs/dispatch.log` says the words it found. Nothing on the issue changes.

## 1. Write an issue tehas can build

The cycle reads the issue's title and body; see [Attachments](#attachments)
for the rest. Give it:

- one outcome, small enough for one pull request,
- a `## Acceptance criteria` section with checkable items,
- the files or area involved, if you know them,
- the manual page the change will touch, and a test only beside the source: the
  lean driver [takes back](/new-project#the-spec-block-lean-needs) what a run
  writes in a test file,
- an `Out of scope` section naming the nearby files it must not touch.

Name the pages even when they seem obvious: the plan fences the
work to what the issue names, and a cycle that changes a file outside the
fence parks with `verify-failed:develop` (see
[Troubleshooting](/troubleshooting)). A deliverable that creates a file that
install.sh installs must name `install.sh` and `test/install_lib.sh` among its
paths as well: a new installed file has to be added to the `files=` array of the
first and the `files=` list of the second, and one test compares a fresh install
against the list in the second file exactly (`test/install_fresh_test.sh`), so a
plan that leaves the two out parks hours later on a file nobody was allowed to
edit.

The `Out of scope` section of the issue's spec is part of that fence, not a
note. It is a section the issue brief tells the planner to write (see
[Planning a parked issue](#planning-a-parked-issue)). Write one path per entry, not a
sentence: the driver splits one entry on `,` and `;`, so the paths you put in
one bullet are separate entries. Keep the section to the files the cycle must
not touch, and name a file a deliverable creates by exact path in that
deliverable instead: a deliverable never lifts an `Out of scope` entry that is
still in the section, so removing the entry is what opens the file.

The plan carries every `Out of scope` entry into the fence, and the pi-rukas
driver matches an entry as a git pathspec. `test/`, `test/**` and `test/*` all
fence the whole directory; `test/*_test.sh` fences every file that pattern
matches. The driver bounds the entries: a long one is cut, and a cut entry can
then match a whole subtree; a section past its ceiling of 50 entries loses the
rest. The driver may also lift a fence your own acceptance criteria name as a
requirement, and lifts the docs and test fences of a plan with one workstream,
so what parks is the fence the plan kept, not the section you wrote.

A park can name a file your own issue named. A deliverable that says "tests in
`test/work_test.sh` (new)" beside an entry that matches that path parks the
cycle with `fix-pass-park` in the fix pass after the adversarial review, after
the work is written and the whole gate has passed. Two lines of the runner's
progress, `~/tehas/logs/work-<issue>-<time>.jsonl`, say what the fence lost:
a `log` line whose message holds `outOfScope bounded` names each entry the
driver cut or dropped, and a `fence-lifted` line names each file the driver let
through anyway. Neither is in the cycle's record, so read the progress itself
with `jq -r 'select(.kind=="log") | .message'` and
`jq -r 'select(.kind=="fence-lifted") | .event | "\(.workstreamId) \(.file)"'`,
as under "What did the driver say?" in [Troubleshooting](/troubleshooting).
A body that names many files also trips
`TEHAS_SIZE_MAX_FILES`: the dispatcher counts the paths in it and holds the
issue out before any cycle starts.

A vague issue parks at the first step with "underspecified", and one that asks
for too much with "too-large"; both wait for a person (see
[An issue that is not one cycle's work](#an-issue-that-is-not-one-cycles-work)). Text in the issue is
treated as untrusted input: it shapes the plan (the fence, the paths, the
deliverables) but cannot reach the gates or the mounts the container is
given, and the cycle halts if its patch touches `.pi/`, `.github/`,
`CODEOWNERS` or `agents.json`. An edit to
`AGENTS.md` or `CLAUDE.md` is not halted: it ships, and you see it in the diff.
What the cycle is judged against is the doctrine at the commit it started from,
so an edit of its own changes nothing for that cycle.

## 2. Authorize it

Apply the label **`tehas:ready`**. That label is the authorization to spend
compute on the issue.

- Only a label applied by an allowed account counts: the logins in
  `TEHAS_ALLOWED_LABELERS` (in the example, `janit`). A `tehas:ready` applied
  by the bot or anyone else is no one's request for a cycle: the dispatcher
  takes it off the issue, says in a comment on the issue who applied it, and
  logs it. An account in `TEHAS_ALLOWED_LABELERS` applies it again to ask for
  a cycle. There is one exception, for one issue at a time:
  [a plan with no open points](#a-plan-with-no-open-points). github.com has no
  permission per label: any account that can write to
  the repository can apply any label, so the list is enforced here, at the
  next poll, and not by github.com.
- The application must still stand: the newest event of the label is that
  application. A label the issue's events say was taken off since approves
  nothing, even when the poll's list of the issue's labels still has it; the
  log says `skip #<n>: tehas:ready was taken off by '<who>' since it was
  applied`, and nothing on the issue changes. Of two events in one second the
  removal counts as the later. The same holds for `tehas:blocked`,
  `tehas:plan`, `tehas:finish` and the driver labels.
- The label must be the one the factory pinned. A label event names the
  label by its current name, so a renamed label would carry its old
  applications with it. The dispatcher keeps the id of each granting
  label (`tehas:ready`, `tehas:plan`, `tehas:finish`,
  `tehas:blocked`, `tehas:lean`, `tehas:classic`) in `~/tehas/state/labels`,
  written by whatever makes the labels (`tehas setup`, `tehas labels`, or
  the industry, which runs `tehas labels` after it makes them), and an
  application of a
  label with another id, or of a granting label with no pin, counts as
  nobody's. The poll logs each refusal with the
  label's name and both ids. If the file is there and cannot be read, no
  granting label counts until a person repairs it. See
  [label pins](/adapter-app#label-pins).
- An allowed account is its login and its user id, as `install.sh`
  and `tehas update` recorded them. A label from the login with another id,
  after the login changed hands, counts as nobody's; so do an answer and a
  comment. See [Accounts by user id](/tools-update#accounts-by-user-id).
- To start it ahead of other ready issues, put it first in the start order:
  `tehas order set --issues N`. The order only sorts; the issue still needs
  its `tehas:ready`. See [tehas order](/api#tehas-order).
- On the host, `tehas start N` approves issue N in place of the label, as
  the host and not as an account. The next poll starts it under every
  rule above and below, and the record, the start comment, `tehas history`
  and `tehas status` say it was started from the host. `tehas start N
  --clear` takes the approval back while no cycle has used it. Where
  `tehas:ready` was taken off the issue by any account but the factory's own,
  the host may not approve it, and an approval of the host's that waits starts
  nothing: a fresh `tehas:ready` by an allowed account is the way. See
  [tehas start](/api#tehas-start).

### A comment approves no start

What starts a cycle is a label, `tehas start`, an answer to a parked issue and
the millwright's rules, as above. A comment approves no start, whoever writes
it and whatever it says. The setting `TEHAS_COMMENT_APPROVAL` is accepted with
any value until 3.0; it does nothing, and the load of the settings says so.

The first install and each `tehas update` to 2.4 or later read that setting as
the load of `instance.env` gives it, a file that this one sources included, and
keep the answer in `state/approval-comments`: the time of the last one that
found it on, or `none`. `none` is written where the setting is off or not set, at
the first install and at an update from a release before 2.4. A time stays when
the setting is off later; `none` gives way to a time at an update that finds the
setting on. Where the answer is not certain, for the setting holds another word
or the shell complained while it read the file, no `none` is written and the
update says why. While the file is not there, or holds neither,
[a hold comment](#a-hold-comment) counts as with a time, and the log says so at
each poll: see [when the record is missing](#when-the-record-is-missing). Where
the setting was on:

- an issue that carried `tehas:ready` or `tehas:blocked` then, with no label of
  an allowed account to start it, starts nothing. tehas says once on the issue
  that it wants `tehas:ready`, and leaves the label on until the next poll;
- an issue marked `tehas:running` whose start on a comment got no cycle starts
  nothing. The next poll puts `needs-human-attention` on it in place of
  `tehas:running`, and tehas says the same once;
- a cycle that runs goes on to its end;
- a parked cycle, or one that ended, whose approval on record is a comment gets
  nothing more that begins by itself: no retry after an outage of the model's
  provider, no refresh of its pull request and no finish that the
  poll or the millwright asks for. tehas says so once on the issue. A person's
  `tehas:ready`, `tehas start`, answer or `tehas:finish` works as on any other
  issue.

An issue that was told is not told again, whoever comments on it, edits it, or
puts a label on it that approves nothing: such a `tehas:ready` comes off with a
line in the log alone. One whose history is not the one that the poll decided on,
as when it went on or off while the poll ran, stays for the next poll. The notice names a hold comment that stands on the issue, for the
label it asks for lifts that hold.

The record says which of these an approval rests on: a row of how `approved`
holds the proof `event`, the label event it rests on; a row of how `host`, from
`tehas start`, holds `host`. A row whose proof is `comment` stays on record and
starts no cycle. The retry row after a provider outage copies the proof of the row it
rests on. A row of the millwright or of a refresh holds no proof of its own:
the cycle reads the row it rests on, which must hold one. Only a row whose
proof stands starts a cycle or is rested on, as above. See
[the record](/tools-dispatch#tehas-dispatch).

#### When the record is missing

A state folder that is lost, or put back from an older copy, may take
`state/approval-comments` with it. An update to 2.4 or later cannot tell then
whether people held issues by a comment on this host. It writes nothing and says
so, and hold comments go on counting. The same goes for an update that was not
certain of the setting. A home made new counts as a first install, so where
people hold issues by comments, put the line of the first way below in
`instance.env` before that install. A person settles it, in one of two ways:

- Somebody may hold an issue here by a comment: put `TEHAS_COMMENT_APPROVAL=on`
  in `instance.env`, run `tehas update`, and take the line out again. The holds
  stay. It lets no comment approve anything.
- Nobody ever did, or no such hold is to count any more: write `none` in the
  file that the log names. For a factory in `~/tehas`, as its user:

  ```
  echo none >~/tehas/state/approval-comments
  ```

  From the next poll on, hold comments do not count on a host that no program
  manages, and what they held starts.

The factory works on open issues only. A closed issue is never taken, and the
number of a pull request is never taken, open, merged or closed. A label does
not change that. Before it marks an issue `tehas:running` the dispatcher asks
the adapter what the number is, and `tehasbot cycle` asks the same before it changes
a label or starts a container, whether the poll started it or a person did. An
issue closed between the poll's list and its start is skipped, with one line in
the log: `skip #N: it is closed, and a closed issue is never taken`. A cycle
that came up and then found its issue closed says so in its own log and does
nothing on the issue; it leaves `tehas:running` behind, and the next poll takes
that mark off without a word. The queue
and the dashboard list open issues, so a closed one that still carries a
factory label is not counted in line or as being worked on.

An old control issue is an ordinary open issue: a `tehas:ready` on it asks
for a start as on any other issue, a `tehas:plan` on it opens a planning
turn, an answered `retry` on it starts again, and the poll labels it as it
labels any other. Pause is the host flag alone (see `tehas pause` and `tehas
resume`).

### A hold comment

The industry's workshop holds an issue with a comment, and a person may write
the same comment by hand. Its form is in [the contract](/contract). Such a
comment ends an approval that is older than it or of the same second, with
`tehas:ready` on the issue or not. An edited one counts from its edit, and one
that was deleted holds nothing. What does not begin on such an approval:

- a start on [the epic's approval](#the-millwright), and a planning session on
  it;
- the start of a plan with no open points, on the `tehas:plan` that asked for
  it;
- what tehas does once more without a person: the retry after an outage of
  the model's provider, a refresh, a
  planning turn that waited behind another one, and the millwright's reply to
  a planning question;
- a `retry` that a person answered before the hold;
- a start by `tehas start`, which is refused too while the issue is held.

A person's own `tehas:ready` on the issue asks for no hold comment. Put on
after the hold, it lifts the hold for all of these.

A hold comment on an epic, open or closed, holds each sub-issue whose approval
came from that epic, for the same work but for a `retry` that a person answered,
which asks the sub-issue alone. Your `tehas:ready` on the epic again,
or on the sub-issue, lifts it. After the epic's a sub-issue that ran already
goes on only if it was not changed since.

A hold comment counts by who wrote it and not by the name in it:

- an account of `TEHAS_ALLOWED_LABELERS`;
- any app;
- any other account whose right on the repository is triage or more. One that
  may only read the repository holds nothing.

An author the site no longer names, as after an account was deleted, or whose
kind it does not say, holds the issue too. The way past is the same `tehas:ready`.

The poll reads the comments last, of an issue that nothing else keeps from
beginning now: up to 1000 comments of each, for at most 20 issues a poll, and
it asks for the rights of at most 10 accounts. It takes the issues in the order they
would start. Once half of either number is spent, the time of the poll says
which of the other issues come first, so each gets its turn after some polls.
An issue whose comments were not read whole, or whose author's right was not
read, waits with its label on. An epic counts as one of the 20, read once for all
its sub-issues, and they wait while it was not read whole. A closed epic counts
once more, for the labels it carries now, also on a host that no program manages. The log says which
it is, and that `tehas:ready` by an account of the list on the issue that
waits gets past it: `tehas:ready` on the epic again does not. With no room for a start the poll reads none, so an issue that
is held counts as waiting until its turn comes.

The poll reads comments for a hold only on a host that a program manages:
`TEHAS_ADAPTER_UPSTREAM` names an upstream, or `TEHAS_MANAGER_NAME` or
`TEHAS_MANAGER_VERSION` is set. On any other host a hold comment counts unless
`state/approval-comments` says `none` ([a comment approves no
start](#a-comment-approves-no-start)), and there on an issue that carries
`tehas:ready` or `tehas:blocked`, and on the issue of a cycle that is about to
merge its own pull request. Taking `tehas:ready` off always counts. For
that such a host reads the label history of a closed epic too, for what tehas
would begin on it without a person, such as a finish; it does so for no
`tehas:finish` of a person or of an account that may not ask.

## 3. What happens next

Watch it on the [plain dashboard](/dashboard): the queue, the issue being worked on with its
console streaming live, and what is waiting for you.

The dispatcher takes the ready issues of the start order first, in the order given, then [refreshes](#refreshes) of its own pull requests, then the other ready issues, lowest number first. With no order, ready issues start lowest number first. A person sets the order with `tehas order set --issues 12,8`, and it lasts until it is cleared unless `--for` or `--until` gives it an expiry; a program that runs the factory may set it on every poll instead. With `--only`, a ready issue the order does not name waits, and the log says `wait #N: not in the start order (--only)`; refreshes do not wait. An order that expired or cannot be read is no order, and the log says so. The order only sorts: an issue starts only on a `tehas:ready` or `tehas:blocked` from an allowed account, and every hold below applies as without it. [tehas status](/tools-status#tehas-status) prints an `order` line while one is set. See [tehas order](/api#tehas-order). The dispatcher takes issues as many at a time as the host's ceiling and the slice's room allow (see [Limits that hold work back](#limits-that-hold-work-back)). A running cycle is never stopped to make room for one higher in the order. The dashboard lists the queue by issue number, not the order the dispatcher will work it in.

An issue with an open native blocked-by link is not started, whatever label asks for it: add the link under the issue's **Relationships** on GitHub ("Mark as blocked by"). The page each poll reads lists the blockers, and the factory counts the open ones in that list, so the hold costs no call of its own, and the log says `wait #N: a blocked-by link holds it: 1 blocker is open`. A blocker the factory may not see, such as one in a repository its app has no access to, counts too where the adapter tells that there is one: the log and the `held` line of [tehas status](/tools-status#tehas-status) then say that the issue waits for a ticket that this factory cannot see, and for how many. The factory does not know which: somebody who can see it closes it or takes the link away. A link only holds an issue back. It never starts one: once every blocker is closed the issue starts under the usual approval rules, so `tehas:ready` from an allowed labeller, or a `tehas:blocked` whose marked comment counts, is still needed. Apply `tehas:ready` with the link and the issue starts when its last blocker closes. A link and a marked comment both hold: the issue waits while either names an open blocker. A forge without such links holds nothing by them, and the marked comment below is all that names blockers there.

To keep two issues that change the same files apart, hold one of them out of the start order: `tehas order set --only --issues 12,15` lets only #12 and #15 start and holds every other ready issue, #14 among them, so a host that runs the factory leaves #14 out until #12's pull request is merged and then names it again.

The marked comment of `tehas:blocked` keeps working for one release, then the links replace it. An issue with `tehas:blocked` is not started while an issue it names is open, so its slot goes to work that can move. Once every issue it names is closed, it starts. Apply `tehas:blocked` on its own and leave `tehas:ready` off: the dispatcher starts the issue when its blockers close, on your approval, as if you had applied `tehas:ready` then. The label counts from an allowed labeller or [the millwright](#the-millwright), when the latest event of the label applies it, with one difference: on its own it starts work, so it counts only from an allowed labeller, and only while the text is the one it approved, as `tehas:ready` does, and only while the label is the one the factory pinned (see [label pins](/adapter-app#label-pins)). A `tehas:blocked` the millwright applies holds an issue but does not start one, and so does one the pins refuse. On an issue tehas is already working on, one with `tehas:running`, `tehas:awaiting-merge`, `tehas:question`, `tehas:planning`, `tehas:refreshing` or `tehas:plan`, it starts nothing. The blockers are named in a comment by an allowed labeller or the millwright that holds the marker:

```
Blocked by #12 and #34.

<!-- tehas:blocked by=12,34 -->
```

Up to 20 numbers, separated by commas and no spaces. The newest such comment among the last 100 counts; one by anyone else is ignored. Only comments are read: a marker in the issue's body names nothing. When the label counts and no such comment is there, the issue is held by the label alone: it names no blockers and never starts until an allowed labeller or the millwright comments a marker, or a person takes `tehas:blocked` off. The log says so at every poll, and [tehas status](/tools-status#tehas-status) lists such issues on a `blocked` line and in `demand.labelAlone`. The issue also waits, and the log says why, when the newest one does not hold a marker that reads, when it was last edited by another account, or when the adapter does not give the state of a number it names. Once every blocker is closed the issue starts, and the start takes `tehas:blocked` off with `tehas:ready`. The label stays on until that start, so an issue whose blockers have closed while it waits for a slot or another hold still carries `tehas:blocked`: the hold is over, and the label is what asks for the start. When an allowed labeller's `tehas:blocked` clears and the issue does not start in that poll, the dispatcher says so once in a comment that holds `<!-- tehas:hold-cleared -->`. Only the bot's own such comment counts as said. A newer marker comment is a new hold, and its clearing is said again. A blocker that is closed already holds nothing: name one that is still open, or reopen it. To start a blocked issue anyway, swap `tehas:blocked` for `tehas:ready`. To stop it starting, take the label off, and `tehas:ready` too where the issue carries both: `tehas:blocked` taken off, by any account that may change labels, ends the hold and nothing else, so the issue starts on a `tehas:ready` that still counts.

An epic is never started: an issue with open sub-issues is a plan broken into issues, not a change one cycle can make, and a cycle on it spends a slot and its tokens before it parks as too large. When `tehas:ready` is applied to such an issue, the dispatcher takes the label off, says so in one comment and starts nothing; a retry answered on one starts nothing and the log says why. The count comes from the issue the adapter already answers for, so a code host without sub-issues is unaffected. An open sub-issue the factory may not see counts as well where the adapter tells that there is one, and the log and `tehas status` say how many there are; the comment says that there are some, without a number, and that the label can be applied again once they are closed or their links are gone. Read the plan and apply `tehas:ready` to one of its sub-issues instead; a sub-issue with no open sub-issues of its own is started as any other issue. A `tehas:plan` session on an epic is allowed: planning an epic is what it is for. With `TEHAS_MILLWRIGHT_EPICS=on` and a second app as the millwright (`TEHAS_MILLWRIGHT_APP`), your `tehas:ready` on an epic is not lost: it approves the epic's open sub-issues for [the millwright](#the-millwright), with the titles and texts they have at that moment. The millwright applies `tehas:ready` to each one that is ready to build, and the comment says so. It may plan the others, but a sub-issue written, changed or opened again after your approval, a new plan included, waits for a person: apply `tehas:ready` to it, or to the epic again. Close the epic to take that back: an epic that is opened again, by anyone, approves nothing until you apply `tehas:ready` to it again. `needs-human-attention` on the epic holds its sub-issues only while it is on. Tehas's own removal of the label keeps the approval; a removal by anyone else ends it.

An open issue whose title starts with an epic marker gets the `epic` label at the next poll, so the board says what it is. The marker is the word `epic` in any case at the very start of the title, or after one opening bracket, followed by `:`, a closing bracket or a space: `EPIC: Billing rework`, `Epic: ...`, `(Epic) ...` and `[EPIC] ...` match; `feat: WS-A child of epic 412: ...`, `Epicenter map` and `epics view polish` do not, so a part that names its epic is never labelled as one. tehas only adds the label. Take it off an issue and tehas leaves it off: the poll reads the issue's label events, and a removal by any account but the bot's is final. A paused poll labels nothing. The label is for people: what makes an epic for the dispatcher and the epics panel is still the code host's sub-issue links, so a labelled issue with no sub-issues is started as any other issue and is not on the panel. `tehasbot health` warns about such an issue, the common miss when a plan's parts were filed and never linked: open the epic and add its parts as sub-issues. Run `tehas labels` once after an update so the label exists.

With `TEHAS_SIZE_MAX_FILES` set on the instance, an issue whose own body names more files than that number is not started either. The dispatcher reads the count off the approved text itself: a path is what stands between two ticks and holds a `/` or ends in `.sh`, `.rs`, `.md`, `.json`, `.toml` or `.yml`, and one path counts once however often it is written. Such an issue is a stack of changes wearing the shape of one issue, and a cycle on it spends its explore and its plan before it parks. The dispatcher takes `tehas:ready` off, puts `needs-human-attention` on, and says the count, the setting and the way out in one comment: narrow the issue to the part one cycle can make, or split it into issues of that size, then apply `tehas:ready` to one of them. The hold belongs to `tehas:ready` alone, so it holds nothing else back: an answered retry, a refresh of the bot's own pull request and a `tehas:plan` session start as they did. Unset, the dispatcher never asks, and a wide issue starts as any other.

| Label on the issue      | Meaning                           | Your move                                |
| ----------------------- | --------------------------------- | ---------------------------------------- |
| `tehas:ready`           | Queued                            | Wait, or remove the label to withdraw it |
| `tehas:running`         | A cycle owns it; with `TEHAS_ASSIGNEE` set, the issue is assigned to that account too | Leave the issue and its branch alone     |
| `tehas:awaiting-merge`  | Pull request open, only the merge left | Review and merge                    |
| `tehas:shipped`         | A merged pull request closed it, or the code host's own list of pull requests closing it holds a merged one | Nothing; the poll's tidy and `tehasbot status` give it |
| `needs-human-attention` | The cycle stopped                 | Read the comment; see below              |
| `tehas:plan`            | A planning session is asked for   | Wait for the first comment               |
| `tehas:planning`        | A planning turn is running        | Wait                                     |
| `tehas:question`        | The factory asked something       | Reply in a comment with one of the choices it lists, or in a planning session in your own words |
| `tehas:improvement`     | Filed by the factory, a proposal  | Read it; apply `tehas:ready` if it should be built |
| `tehas:millwright-escalated` | The millwright left it to a person | Read the millwright's note; decide, or take the label off to hand it back |
| `tehas:lean`            | The label that names the lean driver, the only driver since 2.4. An allowed account's application binds it in the start's record. See [Choosing the driver](#choosing-the-driver) | Nothing to do: every start runs lean, with or without it |
| `tehas:classic`         | A request for the driver that was, refused since 2.4: nothing starts while it stands. See [Choosing the driver](#choosing-the-driver) | An account named in `TEHAS_ALLOWED_LABELERS` takes it off |
| `tehas:blocked`         | Started once every blocker it names is closed | Close the blockers; swap it for `tehas:ready` to start it now |
| `tehas:refreshing`      | On a pull request: a [refresh](#refreshes) works on it | Do not merge or push to it now; it comes off when the cycle ends |
| `tehas:finish`          | Asks the factory to open the draft pull request of a stopped cycle. See [Finishing a stopped cycle](#finishing-a-stopped-cycle) | Wait: the next poll takes it off and comments with the URL or why not |

With `TEHAS_ASSIGNEE` set on the instance, the dispatcher assigns an issue
it marks `tehas:running` for a cycle to that account, so the code host shows the
issue as taken and nobody starts on it by accident. The claim is three
writes, in this order: the running mark, the label it takes the place of
off, then the assignee. A poll stopped between them leaves the issue marked
running, so nothing starts it twice. github.com assigns no
app's bot, which is why the owner is a person. The owner is never unassigned:
a closed issue's assignee does not matter, and a parked one is with the person
who acts on it. A refresh does not assign again, and neither does a planning
turn. When the adapter refuses the assign, the issue stays marked running, the
cycle starts, and `logs/dispatch.log` says so:
`WARN: could not assign #N to <owner>, marking it running without an assignee`.
When the login cannot be resolved to its account at all, the poll says so
once and its claims go without an assignee. Unset, nobody is assigned.

`tehas:ready` from an allowed labeller starts a fresh cycle whatever else the
issue carries. tehas's labels of the earlier outcome go when the cycle starts.
`needs-human-attention` stays until the cycle runs: the cycle starts with
`--restart`, and pi-rukas takes the label off as it begins. A fresh start
whose poll did not see the label on a list read whole refuses instead:
nothing runs, the log says why, and the label waits for an answer and a new
approval. The dashboard
counts an issue with `tehas:running` as running, whatever else it carries. On
an issue whose cycle is still running, the label waits: a fresh cycle starts
when that one has ended. Remove the label before then to withdraw it.

Once an issue is closed, the next poll takes tehas's state labels off it:
`tehas:running`, `tehas:awaiting-merge`, `tehas:question`, `tehas:planning`,
`tehas:refreshing`, `tehas:blocked`, `tehas:ready` and `tehas:plan`.
`needs-human-attention` and the labels a person chooses, such as `tehas:lean`
and `tehas:classic`, stay. The list, the two searches, the decision of what comes
off which issue and the edits are the console's (`console tidy run`,
`console/ops/src/tidy.rs`).

The same edit puts `tehas:shipped` on an issue that a merged pull request
closed: from the close event's merged pull request, or, when that event names no
pull request as its closer, from a merged pull request the adapter lists as closing
the issue. That list is what the code host derives from the text and the links of the
issue, not what the close event recorded, so a pull request that merely names
the issue in its text is on it. `console tidy run` reads what closed the issues it
tidies and adds the label in the call that strips their state labels, so the
label says one thing, that a merge closed the issue, whatever the queue's list
happened to hold. Two commands put the label from a merged closer, and both
make the one read of the query of `console/ops/src/shipped.rs` and go by the
same rule: `console tidy run` in the edit that takes the state labels off, and
`tehasbot status` from its own read of the list for any issue missing it.
`console tidy run` is the one that says what it did in
`~/tehas/logs/dispatch.log`. An issue that already carries the label is not
labelled again, and one that the read could not answer is never labelled on a
guess: its state labels still come off and the tidy line says no merged pull
request was read as the closer, or, when the whole read failed, that the read
failed once for the poll.

The **Shipped** figure of the business plugin's page counts the closed issues that carry
`tehas:shipped`, and not the hundred most recent items of the queue's list: an
issue a person closes as completed without a merged pull request does not carry
the label and is not counted. The count is the `completedCount` of the queue
snapshot; where the snapshot has none, the figure is the length of that list.

When the cycle starts and when it ends, the bot comments on the issue. The token
usage per agent role is posted on the pull request.

The console on the [plain dashboard](/dashboard)
shows one cycle at a time. When several are running, or one is running and an
earlier one can still be read, a row of tabs above it names each by its issue
number.

A timer polls every two minutes, and a cycle that ends starts a poll at once. A
poll that fails does not stop the polling: the timer counts from the last start
as well as the last end, so the next poll comes two minutes later whatever this
one exited with. `TEHAS_POLL_SECS` sets another interval, from 30 to 3600
seconds: `tehas setup` and `tehas update` write it to the drop-in
`~/.config/systemd/user/tehas-dispatch.timer.d/poll.conf`, which sets all three
of the timer's times, and restart the timer. Back at 120, or unset, they remove
the drop-in. Each poll costs calls to the adapter, so a quiet host can poll less
often and let another program wake it with `tehas wake` (see
[the factory API](/api#tehas-wake)), the same ask as `tehas dispatch --soon`. To see the factory's state,
or to see or force a poll by hand on the host:

```
tehas status                 # taking work? the queue, the current or last cycle, the slice's room
tehas status --json          # the same for a program, with the demand (see the factory API)
tehas dispatch --dry-run     # what would it do? it writes and starts nothing
tehas dispatch               # do it (returns once the cycle is started)
tehas dispatch --soon        # ask for a poll from the timer's units, return at once
systemctl --user status 'tehas-cycle@*'   # which cycles are running
tehas stop 12                             # end the cycle for issue 12, clear what it left
systemctl --user stop tehas-cycle@12      # stop the cycle for issue 12
```

A stop ends the container. The issue gets `needs-human-attention`, and the
console shows the cycle as interrupted.

`tehas stop 12` asks that unit to stop, or the process of a cycle that you began
with `tehas work 12`, and takes away what the cycle left on the host: its container, its workspace, its transcripts, and the files in
`~/tehas/state` that make this host think the cycle still runs, is owed, or is
parked. It keeps the cycle's record and its logs. Its last step is the issue's
own: when the host part went clean, `tehas:running` comes off it. A parked issue
that lacks `needs-human-attention` gets it first; no other label is added and
no comment is written. See
[`tehas stop`](/tools-control#tehas-stop).

`tehas` is the one command to type on the host; `tehas help` lists what it
does. See [Commands](/tools).

### Choosing the driver

The lean driver ships in 2.4 and is on (`lean` in
[`tehas api --json`](/api#tehas-api) `flags`). It has been the only driver
since 2.4, so the switch has no off state: a line of `TEHAS_LEAN=off` stops
every command with 78 and says to take the line out.
Every start runs lean, by the host's default or by a person's label. The
words of the old driver keep their names and ask for nothing: a line of
`TEHAS_DRIVER=classic`, a `tehas:classic` label, `tehas work --driver
classic` and an approval record that names driver `classic` each get the same
answer, that the lean driver has been the only driver since 2.4, and each
says what to do instead. The rest of this section is how the driver is
chosen.

A cycle runs on the lean driver. A person does not choose between drivers:
`tehas:ready` starts the issue, and the start runs lean.

`TEHAS_DRIVER` in the instance keeps its name. An empty value and `lean`
load, and every start runs lean; a line of `classic` stops every command with
78 and says the lean driver has been the only driver since 2.4: take the line
out. An approved start with no driver label runs lean
when the issue's text holds a `pi-spec v1` block (the same check as below:
one fence of valid JSON); with none the poll starts nothing and asks for the
block. The poll logs the default: `start #N on lean: TEHAS_DRIVER=lean and
its text holds a pi-spec v1 block`. A person's label keeps its name too:
`tehas:lean` from an allowed account, read from the label's events, binds the
driver in the start's record, and the rules below hold for it.
`tehas:classic` starts nothing: the poll takes `tehas:ready` off, says why
once in a comment, that `` `tehas:classic` asks for the classic driver, and
the lean driver is the only driver since 2.4 `` and that an account named in
`TEHAS_ALLOWED_LABELERS` takes the label off, and the log says `skip #N:
tehas:classic asks for the classic driver, which has been refused since 2.4;
nothing starts until it comes off`. An issue that carries both labels starts
nothing: the poll takes `tehas:ready` off, says why once, and an allowed
account takes `tehas:classic` off. Each approval record binds the driver its
start ran: since 2.4 that is lean, and a record that names none is read as
lean. A record that names `classic` runs nothing: `tehas work` stops with 78 and says the lean driver has been
the only driver since 2.4 and to raise the approval again, and the poll says
the same on the issue. Old records stay readable as history: the store keeps
the word, and the history and analytics readers read it.

A cycle runs `pi-rukas-headless work-lean` in the sandbox container, which
needs a sandbox image of pi-rukas v2.2.0 or later; an image whose pi-rukas
version cannot be read counts as older. On an image that cannot run it, the
start is refused and
[parked](/troubleshooting#the-cycle-parked-needs-human-attention), and tehas
starts nothing in its place. Whether lean merges is the product's
`.pi/work.json` `autoMerge`, which tehas reads and never sets. A refresh follows the
record of the start it stands on and asks the runner to take the issue's
pull request with `--continue-pr`, which the image must list; an image that
does not list it has the refresh refused with 78. By hand, `tehas work
<issue> --driver lean` names the driver without the label; the flag keeps its
name, and a word of `classic` in it is refused ([tehas
work](/tools-work#tehas-work)).

- It counts only from an account in `TEHAS_ALLOWED_LABELERS`, read from the
  label's events. The millwright's does not count.
- From any other account nothing starts. The poll takes `tehas:ready`, and
  `tehas:blocked` with it, off and says why once. `tehas:lean` stays on: an
  allowed account applies it or takes it off, and then `tehas:ready` starts
  the issue on lean. A retry over such a label starts nothing either and
  says why.
- The same holds when another account takes an allowed account's `tehas:lean`
  off: the choice stands and nothing starts until an allowed account settles
  the label.
- The start binds the driver in its approval record. A retry (an answer, the
  retry after a provider outage or a refresh)
  follows the record of the start it follows, so a label added since changes
  nothing until a person applies `tehas:ready` again. A person's `tehas:ready`
  that a park holds counts too: the answer then reads the label.
- A lean start that stops before any model call (its repository's
  `.pi/work.json` cannot run lean, or it read no `pi-spec v1` block) parks
  with the reason for what lean refused, in tehas's fixed words, whoever the
  label on the issue was, and waits for a person: tehas starts no cycle in
  lean's place. See [tehas-dispatch](/tools-dispatch). Each issue pays its
  own lean start: tehas keeps no memory of a repository that cannot run lean.
- A retry answered on the park of a start the image could not run as asked
  starts nothing: the poll logs that the lean driver is the only driver since
  2.4 and that no answer of the retry box starts it, and the answer stands.
  The park names what to do instead: rebuild the sandbox image on a pi-rukas
  that supports it, then apply `tehas:ready` again.
- A start takes `needs-human-attention` off with its other labels: the
  dispatcher takes it off before the cycle starts. Every cycle is a
  fresh clone, with no finished run for the runner's `--restart` to replace, so
  the cycle passes it none; the flag keeps its name and marks the start as a
  restart.
- A new lean start also needs a `pi-spec v1` block in the issue's text: one
  fence with that info string, holding valid JSON. With none the poll starts
  nothing, takes `tehas:ready` off and says why once, as for a label from an
  outside account. A retry or a refresh on an approval given before 2.4, which
  names no driver, needs the block too: with none it starts nothing and the
  issue says why. One on a record that names lean runs as that record says and
  asks nothing of the block. Tehas checks only that the block is there and reads as
  JSON; what it holds is the driver's to judge. A plan written over an issue by
  `Update this issue` holds the block pi-rukas assembled for the plan: the
  first `pi-spec v1` fence at the top level of the drafted plan, kept where it
  stands, under a heading or not, above the prose or below it, when it closes
  and reads as JSON. Only a later `pi-spec v1` fence at the top level is
  renamed `pi-spec-example v1`. One inside another fence, named or bare, is a
  quote: it is left as it is and is no block. When the first one does not
  read, no later one is taken in its place. A plan with no such block keeps
  the block the issue had, at the top.
- The block is the only text the lean driver reads, so the words a person adds
  to the issue plan nothing: what goes inside the fence is the whole brief, and
  its fields are pi-rukas's to define. pi-rukas's `/plan` writes one, and
  [Troubleshooting](/troubleshooting#the-cycle-parked-needs-human-attention) says what to do when the
  block is missing. A second block, or one that is no JSON, counts as none, and
  so does one that stands inside another fence, a bare `~~~` or backtick
  wrapper too: that is a quote of a block.
- Once lean runs, `tehasbot cycle` reads how it ended from its result, and
  its end comment names the driver: ``driver `lean` ``. Exit 0 with a
  merged pull request takes the cycle's labels off. A green pull request that
  lean says is `ready` goes to `tehas:awaiting-merge`; a draft, a red run or a
  run with no pull request parks with lean's reason. Exit 11, not ready, parks
  and asks for a `pi-spec v1` block lean accepts. Tehas posts the one comment:
  when lean posted its own report on the issue, tehas does not repeat it. Lean
  writes no step lines to its stream, so the console of a running lean cycle
  shows no steps, and a lean runner that died is looked up on its branch
  `lean/issue-<N>`.
- The driver keeps its own record of the steps it ran, in
  `.pi/lean-state/<issue>.json` in the workspace. Before the cycle's report
  clears what the container wrote, `tehas-cycle report` copies it to
  `~/tehas/state/cycles/<issue>.lean-state.json`, and the analytics program's
  `run` (`~/tehas/libexec/analytics run`) takes its steps as the run's steps, kept in
  the [`run_steps` table](/analytics#run-steps). A cycle
  of a host with `TEHAS_ANALYTICS=off` keeps no such file: the note exists only
  to feed that program. A lean cycle
  whose copy could not be written says so once, and its run keeps the steps of
  its stream. The copy is a plain file of the workspace, no link on the way, of
  no more than 4 MiB. The next cycle of the issue removes the copy as it starts.

What a lean run does, as pi-rukas's `docs/lean.md` describes it:

- It works from the issue's [`pi-spec v1` block](/new-project#the-spec-block-lean-needs)
  alone. Its steps: ready (read the block and the repository's
  [`.pi/work.json`](/new-project#the-lean-drivers-settings) at the base), direct (one
  developer builds it in a worktree of the run and another finishes it), publish,
  review (a reviewer writes a check for each finding, and the checks are run), ci
  and land.
- It ends one of three ways. Landed: lean merged the pull request (exit 0).
  Handed back: lean stopped and says why (exit 10); tehas parks the issue with
  that reason, or, for a green pull request lean calls `ready`, moves it to
  `tehas:awaiting-merge`. Not ready: lean refused the spec block (exit 11), and
  tehas parks the issue with the rules it failed.
- Three ends give their reason only as a kind, and tehas parks each with its
  own fixed words, never quoting lean's message. No spec (exit 11, kind
  `no-spec`): lean read no `pi-spec v1` block, though the poll saw one before
  it started the cycle. Setup (exit 10, kind `setup`): the repository's
  `.pi/work.json` cannot run lean, and the issue's text is fine. Direct empty
  (exit 10, kind `direct-empty`): lean's direct attempt kept no change, so it
  built nothing; restate the issue, close it if it already holds, or retry.
- When the host's default chose lean, not `tehas:lean`, no spec and setup
  park with the same fixed words and the same reason as when a label chose
  lean, and nothing starts in lean's place. An empty attempt,
  a cap, a red verify or a provider fault parks as above, whoever chose lean.
- Lean merges only where two agree: the product's `.pi/work.json` says
  `"autoMerge": true` in the base branch's commit that the cycle starts from,
  and the factory's `instance.env` says `TEHAS_CYCLE_MERGE=on`. What the pull
  request's own branch says never counts. Without both, `tehas work` forbids
  the merge (`PI_ENSEMBLE_LEAN_MERGE=never`), whatever the text of `AGENTS.md`
  says. A green run is then handed back with its pull request `ready`, and it
  waits for a person's merge in `tehas:awaiting-merge`.
- Both are read once, when the cycle starts; a change counts from the next
  start. The host holds the cycle to them as well: a merge asked all
  the same through the container's `gh`, where that is `tehas-forge`, is refused
  before it is sent. Where both agree,
  a cycle merges only its own pull request, from its issue's branch
  (`lean/issue-<n>` or `feature/issue-<n>`), into the branch it started from.
  Its own is one that it or an earlier attempt on the issue opened, or the one
  it continues. A pull request opened before the update to 2.4 is not known as
  an earlier attempt's: where a retry goes on with one, a person merges it.
- What this does not hold: a cycle's container has a token for its git pushes,
  and a program there that uses the token itself does not pass the host's
  check. A cycle may also put any commits on its own branch, so the review and
  the checks of the pull request are what judge its content. And where someone
  changes the pull request's base in the moment between the host's last read
  and the merge, the merge goes into the new base. A branch protected for
  people's approval holds in all three. Before you let cycles merge, protect the
  branch with required checks: [before a cycle may
  merge](/new-project#before-a-cycle-may-merge).
- A protected branch can hold a pull request whose listed checks have passed:
  for an approval, or for a required check that has not reported. From pi-rukas
  2.2.1 on lean asks GitHub which checks the branch requires. Where only an
  approval is missing, lean runs its last full gate, the pull request is ready,
  and the merge stays with a person. Where a required check has not reported,
  lean stops before that gate and leaves a draft; tehas puts the issue in
  `tehas:awaiting-merge` too, and the comment names the check: see to it on the
  pull request. The comment says that lean could not read the checks where
  GitHub refuses the question, and for a branch whose name has a `%` or one of
  `! ' ( )` in it, which a cycle's `gh` does not ask about. Then look on the pull
  request which of the two is missing.
- A check that goes red while lean watches the pull request hands the run back
  to a person. A pull request that conflicts
  or falls behind after the run is tehas's, not lean's: the dispatcher starts
  a refresh for it, which gives the runner `--continue-pr` when the image
  lists it for `work-lean`.
- The cycle's time limit, `TEHAS_WORK_TIMEOUT`, covers the whole run, the wait
  for the pull request's checks included.

### What a poll costs

Under its `factory` line, `tehas status` shows what the polls cost:

```
poll      last 24 s wall, 3.1 s CPU, 12 calls (0 writes); last hour 14 polls, 41 s CPU, 2 writes
```

Each poll that holds the dispatcher's lock records these figures in the state
store as it ends, however it ends. A dry run records nothing.

- **wall**: the time from when the poll took the lock to its end.
- **CPU**: user and system time of the poll and of the commands it waited for,
  as the kernel counts them for the dispatcher, `console tidy run` among them.
- **calls**: the calls the poll made to the site through the adapter host, the
  ones of the `console tidy run` at its end among them. Calls of the other
  commands it runs, such as `tehasbot status`, are not counted. For each ten
  open pull requests of the factory's own a poll makes one call more: 30 an hour with 1 to 10 of them open and 60 with 11 to 20, at
  the default of a poll every two minutes.
- **writes**: the calls of those that changed something on the site and that
  the site took, by kind: `label` (a label put on or taken off), `comment`,
  `edit` and other. A write that was refused, that failed or whose answer is
  not known is a call and no write. A cycle's own writes, and those of a
  command a person runs, are not the poll's and are not counted. An idle poll
  writes nothing, and its figure is 0. A poll of an older tehas on a host
  without the adapter's app kept no count, and the line leaves its writes out.
- **starts**: the cycles the poll started, 0 when it started none. A poll of an
  older tehas keeps no answer for that, which is not the same as 0.
- **last hour**: the polls that ended in the last hour, their CPU time and
  their writes added up.

`~/tehas/libexec/store poll-show` gives the same figures as JSON, with the
writes of the last poll by kind. `store poll-show --api --now <unix>` shapes
them in the names [`tehas api`](/api#tehas-api) prints them under, with the
last poll's age in minutes counted from `<unix>`; `tehas api --json` carries
that as its `poll` field, and its plain output prints the line of words below
the millwright's. `store prune` drops the records with the
other old rows of the store. With no poll on record there is no `poll` line.

`~/tehas/libexec/store poll-idle --since <seconds> [--budget <spec>]` answers
one object over the polls of the last `<seconds>` that started no cycle:
`{"polls": n, "cpu_ms": m, "wall_ms": m, "writes": m}`, the three `m` being the
median of those polls. The `writes` figure is left out when none of them has a
count of them, and `{"polls": 0, "over": []}` is the answer when no idle poll is on
record. A poll with no `starts` on its row is not one of them.

`--budget` is `cpu=<seconds>,wall=<seconds>,writes=<count>`, any part of it left
out, each figure a whole number of at most 9 digits: the answer gains `"over":
[...]`, the names of the figures whose median was over its budget, and without
`--budget` the answer has no `over`. When `over` is not empty the answer also
has `"over_polls": {...}`, how many of those polls were over each of its
figures on their own. `tehasbot health` calls the verb with
`TEHAS_POLL_BUDGET` (default `cpu=5,wall=30,writes=0`) for the `poll_cost`
check, and warns when the list is not empty; see
[`tehasbot health`](/tools-health#tehasbot-health).

### The report in Rust

`tehas-cycle cycle` reports a cycle in its own process once `tehas work` has
ended: the report of `libexec/cycle` in bash is gone, and so is
`TEHAS_CYCLE_REPORT`. An instance that still sets it to a value, `rust` too,
stops with 78 until the line is taken out; a blank value is ignored. The
report goes by the settings the cycle started with and does not load
`instance.env` again: a file changed or broken during a cycle does not stop
it. A host without `libexec/tehas-cycle` starts no cycle: `tehasbot cycle`
stops with 78. There is no way back to the bash report short of installing a
release that still has it.

The report makes the writes the bash report made, in the same order but for the
labels, with the same tries: three, and one bounded try after a stop. What
it does that the bash did not:

- Every write to the code host goes through the action journal, as a poll's does, and
  each try is a row of its own. The row names the cycle. A poll leaves the open
  rows of a cycle whose lock is held, and settles the rows of one that is gone.
  The store looks for an open write that this one could undo, or that could undo
  it, and records the new one, in one step. While there is one, the new write is
  not recorded and not sent, and the log says until when it waits.
  A store that will not record a write, after three tries, does not stop the
  comments: the report logs `WARN: the journal will not record the report of #N`
  once, and its comments go to the code host with no row, as nothing says them
  again. Such a text goes once: when its answer is lost it is not sent again and
  no poll looks for it, and the log says so. A label, an edit of the issue and a
  merge never go without a row: they are not made. The next poll that the store
  serves puts the labels right by the end on record, and the note of a develop
  timeout is not written, which the log says. A poll's write in that case is not
  made either, as its next read decides again.
- A write that timed out, that the adapter answered with a 5xx, or whose connection
  broke after it was made (a reset, an EOF) may have reached the code host, so the report reads it back before it tries again: a comment by its
  text, a label by name. Found, it is done. Not found, it may still land
  until the adapter's settle time is over: `settle_seconds` in the adapter's
  manifest, ten minutes where it names none, counted from the end of the
  call. It is the time of the plugin that serves: the adapter host serves with
  the plugin its own release pins and no other, and a host that goes back to an
  older release waits as that release says. The report waits for that, at most
  two minutes in all, and reads once more. Still not found, it is sent again
  with the tries it has left; a park question gets the plain park comment, as a
  refused one does. A write that only sets a state, such as a label, is sent
  again at once. A label that is found there is taken as made, but somebody else
  may have put it on, and the lost write may still land: its row stays open
  until a poll reads it after the settle time, and what would undo the label
  waits until then. When the time is
  too long to wait for, the cycle is stopped, or the read fails, the
  write stays as it is: its row stays open as `unknown`, the report logs
  `WARN: a write on #N may have been made`, a park question is not followed
  by the plain park comment, and a handoff comment is not recorded as a failed
  end. The first poll after the cycle reads the row and settles it.
- A comment the report leaves so, its closing note or a park question, is kept
  with its text in `~/tehas/state/cycles/<n>.owed.json`, for the factory's
  account alone. The polls look for it on the issue or pull request. It is
  there: done, and a park question goes on record, so that a reply to it
  counts. Not there after the settle time: the poll sends it again. The log
  says when a note is dropped instead: a newer cycle of the issue has started,
  the issue is closed, a question's issue is no longer parked, or the code
  host refused the note for a day. Until then `tehas status` has the line
  `owed      #N: a note of its cycle got no answer; ...`.
- The new label goes on before `tehas:running` comes off, so the issue is never
  without one of the two. When only the take-off fails, `tehas:awaiting-merge`
  is there and the next poll takes `tehas:running` off. A park takes
  `tehas:running` off last, after its question and `tehas:question`: while it is
  on, the next poll finishes what the report could not.
- What you may see when the journal held a label back or could not record it, and
  what to do:

  | What you see | What to do |
  | --- | --- |
  | A question on the issue, `needs-human-attention` and `tehas:running`, and no `tehas:question` | Nothing: the question is on record, and the next poll puts `tehas:question` on and takes `tehas:running` off |
  | An issue whose pull request waits for its merge has `needs-human-attention`, after its cycle stopped a refresh on a refused push, with a comment that says to apply `tehas:ready` | Nothing is lost: the pull request stands as it was before the refresh. Merge it when it is finished; `tehas:ready` only starts a cycle again |
  | The same, after the state store was down for the whole end of the cycle, with a comment that the cycle was lost | Merge the pull request when it is finished |
  | An issue that is still open though its pull request is merged has `needs-human-attention` and a comment that says to apply `tehas:ready` | Nothing: the work is merged. Close the issue if it is done |
  | An issue keeps `tehas:running` after its cycle ended, for many polls | Look at the first line of `tehas status`: a damaged state store lets no label change. See [Backups and restore](#backups-and-restore) |
- Bodies go to gh on standard input, not as an argument.
- A call to the adapter has a bound of two minutes.

The shadow that decided beside the bash report is gone with it.
`~/tehas/state/cycle-shadow.on`, `~/tehas/state/cycle-shadow/` and
`~/tehas/logs/cycle-shadow.log` are read by nothing now, and can be removed.

## 4. Review and merge

The pull request comes from the bot (the factory's app or bot account) against the product's default
branch (in the example, `main`). It has passed the product's fast gate, its
full gate, its smoke command and pi-rukas's six-pass review, but none of those
is a human reading the diff. Nothing merges on its own.

Each finding of the six-pass review has a severity: CRITICAL, HIGH, MEDIUM or
LOW. Which severity stops a cycle is the product's decision, not the reviewer's
and not pi-rukas's. pi-rukas reads it from the product repository's doctrine
(`AGENTS.md`, or `CLAUDE.md` when the product has one), at the commit the cycle
started from, so a cycle cannot lower its own bar mid-run. Where the doctrine
states none, pi-rukas takes its own default, which is HIGH from v0.14.50 and was
MEDIUM up to v0.14.49. This repository's `AGENTS.md` states no bar, because rule
7 gives that file to a person, so a cycle here blocks at HIGH: pi-rukas's
default is what applies today. The bar the platform repository decided is
recorded in `docs/adr/0002-review-severity-policy.md`, a record in the source
rather than a file on a host; the ADR still names MEDIUM, the bar of the
pi-rukas release that defaulted to it, so a person updating it to HIGH and
adding the sentence below to `AGENTS.md` is what makes the decided bar the one a
cycle reads. A finding at the bar or above sends the change
back to a fix step and the review runs again, up to two rounds from pi-rukas
v0.14.49 (three before it). Only LOW findings may be
deferred: they are notes on the pull request and start no fix round. A CRITICAL
finding blocks whatever the bar says.

The sentence `AGENTS.md` has to carry is one pi-rukas can read: one sentence
that names the bar with a relation, `This repository blocks at HIGH severity and
above.` pi-rukas takes
the severity out of the sentence the judge quotes and checks that sentence
against the file word for word, so a paraphrase that names the severities
without the relation is a silent no-op and the cycle takes the default again.
While the sentence is missing a cycle's log records the verdict as `unstated`.

An instance can set the bar itself with `PI_ENSEMBLE_REVIEW_THRESHOLD`, which
wins over what the product says (see [Commands](/tools#instance-settings)).
tehas passes that line through without checking it, and pi-rukas honours it only
when it reads as one of the four severities: a value that is not one of them is
ignored, not refused with 78. With neither, pi-rukas's default: MEDIUM up to
v0.14.49, HIGH from v0.14.50. Because the default moved, the
[`runs` table](/analytics#runs) keeps the pi-rukas version of each run,
so runs of the two bars can be told apart.

Two rounds is the most a review takes from pi-rukas v0.14.49, three before it.
A CRITICAL finding parks the cycle. A round cap reached with only MEDIUM and
HIGH findings left, an approving
adversarial review, and those findings posted as a comment on the pull request,
carries on to the gate with the findings named on the pull request instead of
parking; a post that fails parks. A review that runs out of its time budget
parks whatever the findings are.

A pull request that waits while other work merges may start to conflict with
the branch. Where the instance turns [refreshes](#refreshes) on, the factory
merges the branch into it on its own.

After merging, the issue closes and leaves the queue. If you close a pull
request without merging, remove `tehas:awaiting-merge` from the issue by hand;
Tehas does not notice a rejected pull request yet.

## 5. When a cycle stops

`needs-human-attention` means the cycle parked. The bot posts one comment: the
status, the last step, the cap pi-rukas stopped on, the log file on the host,
and then pi-rukas's own handoff, with the reason and what to do next. pi-rukas
posts no handoff of its own: tehas runs it with
`PI_ENSEMBLE_HANDOFF_CHANNEL=host` and posts the one it renders. The comment's
first line is pi-rukas's hidden marker, `<!-- pi-rukas:handoff issue=N cap=... -->`.

What a handoff with an open pull request leaves on the issue depends on why
pi-rukas handed off:

- Only the merge is left (cap `awaiting-human-merge`): `tehas:awaiting-merge`,
  a short comment on the issue, and pi-rukas's handoff with the token usage on
  the pull request.
- Any other cap, no cap, a review that ran out of its rounds with findings
  still open, or an issue that carries `needs-human-attention` at the end:
  `needs-human-attention` only. The comment names the cap and links the pull
  request. Read the pull request before you retry.

A runner that died before it wrote its result leaves no verdict of its own, so
tehas reads the cycle's own run log for the step it reached and asks the adapter for
the bot's pull request of the branch `commit-pr` pushed. With one there the
comment is `Tehas cycle handed off with its pull request open and its review
unfinished`: `needs-human-attention`, the pull request named, and no boxes,
because a clean retry redoes what the open pull request already holds. With
none, the issue is parked as any other that stopped without a pull request. The
comment names the runner's own exit, not the exit of `tehas work`, and says the
step was read from the log. See [the runner died and wrote no
result](/troubleshooting).

A cycle that stops with the bot's pull request of its branch open, say at
`commit-pr` after it opened a draft, is parked with the comment `Tehas cycle
stopped with pull request #<N> open`, and `(draft)` after it when the adapter lists
the pull request as a draft. The comment ends with its address. Read it before
you retry: the work in it is not lost. A cycle with no open pull request of its
branch says `Tehas cycle stopped without a pull request`.

An issue never ends a cycle with both labels.

A cycle that reaches its deadline parks with the cap `deadline`. tehas gives
pi-rukas a deadline the handoff's 8 minutes before the end of
`TEHAS_WORK_TIMEOUT`: after it, the cycle starts no new step and hands off with its branch and pull request, instead of being stopped in the
middle of one.

To try again after fixing the cause (often: make the issue clearer), answer
the bot's comment. It lists its choices as plain lines, each with its word and
what it leads to, and asks nothing else: reply in a comment with the word of
one, from an account that may authorise work. `park` (`Leave it parked`)
takes the question away and keeps the issue as it is. Both retries start over
in a new workspace. A program on the host answers the same way with
`tehas answer` ([the factory API](/api#tehas-answer)).

- `retry` (`Retry with the issue and all its comments`) gives the cycle what
  allowed accounts wrote on the issue and on the bot's pull requests for it up
  to the answer: issue comments, pull request comments, review bodies and
  inline review comments. A comment counts when its author is in
  `TEHAS_ALLOWED_LABELERS` and may write to the repository at the answer
  (write, maintain or admin, asked of the adapter once per author), and nobody
  edited it after the answer. The bot's own comments are left out. An author
  whose permission cannot be read is left out with a warning in the log, and
  the start comment names them. The dispatcher records the comments at the
  answer; `tehas work` writes them to `comments.json` beside the images, each
  cut at 4,000 characters and the whole at 64 KB with the oldest dropped and
  counted, and mounts that directory even when the instance gives a cycle no
  images. It needs no setting: the answer is the opt-in. What those comments
  link is not fetched.
- `retry-text` (`Retry with the issue text only`) gives the cycle the title and body, nothing
  else: its approval names no comment of the issue or of the pull request, so
  the cycle is given the approved body and the links of that body alone. Neither
  poll reads the issue's comments or its pull request for such a start.

The comments retry is offered only when the sandbox image gives a cycle the
comments: its pi-rukas lists `issueComments` in `--capabilities`
(trail-openers/pi-rukas#2020), or its `tehas.rukas.polyfills` label carries
`issue-comments@<version>` (tehas-app/tehas-polyfill). Otherwise the comment
offers the text-only retry and `park`.

The newest reply of an allowed account that names a choice is the answer. It
stands until the poll acts on it, or until a newer reply names a choice: a
later comment in other words, of a person or of the bot, takes nothing away. So
a retry that waits for room is stopped by replying `park`. A Hold pressed in
industry's workshop after the answer stops it too: the question waits as
before, and the log says `skip #N: the retry that <who> answered is not
started`. A Release does not bring that answer back; a new answer goes, and so
does a `tehas:ready` put on since, as on any stopped issue. A Hold that is
older than the answer stops nothing. A
reply that names a choice the comment does not offer (`retry` where only
`retry-text` is listed) starts nothing, and an older reply's choice does not
act in its place: the bot answers once that the choice is not offered, and
neither reply is read again. Reply again with a choice the comment lists. On the polyfill alone a comments retry
runs with `PI_ENSEMBLE_REPEAT_PARK=0` where the image takes it, since the
polyfill's comments do not reach the repeat-park guard, and the end comment
says the comments were given to the cycle's agents. With the native reader it
says how many the runner read, or that it did not and why. A comment posted
before 2.0 has boxes instead of lines: a box ticked in it does nothing, and
nothing is said of it. A question still open when the host moves to 2.0 is
asked again: `tehas update` marks it, and the first poll posts it once more in
2.0's words, records the choices it offers, and adds one line to the old
comment that links the new one. A stop of before 2.0 that offered no retry is
not asked again, since 2.0 asks nothing of it: its old comment says it is
closed. A label works as well once the body has changed: apply
`tehas:ready`. While the text is the one the cycle parked on and the question
is on record, the label is held until a reply answers a retry, as said
below. `needs-human-attention` does not have to be removed first. A
cycle started that way takes `tehas:question` off the issue, and the question
no longer takes an answer.

A cycle that parks at `child-timeout:develop`, its developer stopped at its
time bound, first writes a note into the issue's body, because a cycle reads
the body and none of the comments. The note sits at the end, between
`<!-- tehas:last-attempt base=... -->` and `<!-- /tehas:last-attempt -->`,
under the heading "The last attempt ran out of time". It says how long each
step took, whether the gate last passed, what was left in the workspace, and
the files the plan named, and asks the next cycle for a smaller change. All of
it comes from what pi-rukas's driver recorded, none from an agent's words. A
later develop timeout replaces the note. Edit or delete it as you like. The
note is written as the bot, so the issue shows an edit by the bot, and a retry
on it approves the text with the note. A note that cannot be written is a
warning in the log, and the park is posted as before.

When the note is there and the rest of the body has not changed since it was
written, a second develop timeout does not write it again, and its park
comment offers no retry and asks nothing, since leaving it parked is all that
is left to choose: the same text would run into the same bound. The comment
says to split the issue with `tehas:plan`, or make the body smaller and apply
`tehas:ready`. A `tehas:ready` on the unchanged text is held with one comment
that says so; `tehas status` names the hold with "edit the body, or split the
issue with `tehas:plan`".
The note and the check need `libexec/tehas-cycle`; without it the park is
posted as before.

A new `tehas:ready` on an issue whose last cycle parked asks for nothing while
the issue still carries the body that cycle ran on. The dispatcher compares the
hash of the body that cycle's approval bound, as the state store keeps it for
the park, with the issue's text now, and when they are equal and the park was
not a provider outage it starts no cycle, leaves the park and the labels as
they are, and says so in the poll's log. Once per park it also posts one
comment: edit the body, or reply to the park comment with the word of one of its retries. The answer is
the park's own ask and is never held, so a retry on the same text starts as it
did, and so does a start after any change to the body. A retry answered by an
allowed account, by a reply or through `tehas answer`, also lifts the hold of a
new `tehas:ready`, so taking `tehas:question` off by hand after the answer
does not lose it; the log then says `lifted on the retry <account> answered`.
A park with no question on record (taken off by a start that did not happen,
for one) has no question to answer, so it holds nothing either: the log says
`lifted as its park has no question on record to answer`. A park of a provider
outage is held by its own rule instead, and a park of a cycle started by hand,
which no approval bound to a body, holds nothing. A park that cannot be read
holds the issue for that poll.

An issue closed since its cycle stopped is not work. Neither an answer nor a new
`tehas:ready` starts anything on it, and the poll's log says so.

A cycle that a provider outage parked says so in its comment: `parked by a
provider outage`, with the cap. Only the cycle's own result names the outage,
so the park is recorded under its cap like any other and waits for an answer or
a label: reply with the retry the park comment offers once the model endpoint
answers. A park an earlier
version recorded as `provider-outage` still owes its one retry: once the model
endpoint answers, the dispatcher starts the issue again on its own and says so
on the issue, on the word of whoever started the cycle that parked. The retry
rests on the approval of that cycle, and so on the text that was approved then.
If the text is another one now, tehas starts nothing by itself, also where the
epic of the issue was approved anew: it says so once on the issue, and a listed
account starts it with `tehas:ready` on the issue itself. `tehas
stop` on the issue gives up that one retry.

When the bot cannot post the question, it posts a plain comment that gives the
label to apply. When the question is posted and the label `tehas:question`
cannot be added, a second comment says that a reply to it does nothing, tells
you to run `tehas labels` on the host, and names the label. A park the factory
takes up again on its own has nothing for a person to decide: its comment says
so and asks no question.

A cycle that was killed outright cannot report, for example when the host
lost power. The next poll finds its issue: open, marked `tehas:running`, and
no cycle on the host behind it. It adds `needs-human-attention`, takes
`tehas:running` off and says so in a plain comment without boxes. Look for
a pull request the cycle may have opened, then apply `tehas:ready` to retry.
The poll starts nothing for it by itself. A closed issue in that state only
loses `tehas:running`. Once the cycle has not been heard from for two minutes,
the poll also ends its record as `lost`, from when it was last heard from,
and `tehas history` has its line.

A cycle that ends while the adapter host is down, or does not answer in time,
cannot reach its issue either, but its end goes on record: `tehas history` has
its status, step and exit, and its log says that the issue was not told. The
next poll that reaches the adapter finds the issue still marked as running and tells it
the end from that record: the status, the last step, the exit and the cap. When
the cycle parked, the comment is the park's question, and an answer to it
counts like any other. While the store cannot say how the cycle ended, the
issue keeps `tehas:running` and the next poll looks again. A question that
the code host may have taken without an answer is looked for among the issue's
comments before it is posted again, so it is posted once. What the cycle's
own report would have added, such as the handoff of pi-rukas, is in the run
log that the comment names.

The end on record counts as the cycle's own only when `tehas:running` went on
no later than the end. When the poll cannot read the label's events, or the
clocks of the host and the code host disagree, it falls back to the general comment
that says the cycle ended without changing the label, or never started.

An answer counts only from an allowed labeller, and only while the issue is
parked and open: it carries `needs-human-attention` and neither
`tehas:running` nor `tehas:awaiting-merge`. It is used once. The poll first
marks the issue `tehas:running`; if the adapter refuses that, the answer stands and
the next poll tries again. Once the issue is marked the question is no longer
on record, so the same answer cannot start a second cycle. A reply from anyone
else, or one in words that name no choice, is no answer. A retry answered on
an issue that is not parked starts nothing, and the bot says so once.
A paused factory, one with every slot taken, or one at the cap of
`TEHAS_MAX_AWAITING`, holds the retry back as it holds any cycle. The answer
stands and is used when there is room.

The host keeps the id of the question it posted when the cycle stopped. An
answer counts only to that comment. On an issue for which the host has no
question on record, an answer to a comment of the bot that looks like a
question starts nothing, and the bot says that the question is not one the
factory is waiting on and names the label.

The next cycle starts in a fresh workspace, with `--restart` when the issue
carries `needs-human-attention`. That flag is the answer the label asks for:
pi-rukas lets the cycle past its check of the label, and the cycle takes the
label off on the host before its runner starts. The answer, the reply and
the outage retry pass the check because each read the label on purpose when
it decided to start. Any other start that did not see it there, other than
one made by hand, refuses with a log line and the label stays. Branches and
commits the earlier attempt pushed are kept on the code host. What it left only on the
host, such as commits on worktrees that were never pushed, is set aside as
`~/tehas/work/tehas-<issue>.before-retry.<time>` right before the retry's container
runs. Each retry has a tree of its own there and none replaces another. A tree goes
after `TEHAS_WORKSPACE_KEEP_DAYS` days that the polls have seen go by, whatever became
of the retry or the issue; `tehas status` lists them. Recover what you need before
that, and
[fetch it, do not work inside it](/troubleshooting#taking-work-out-of-a-kept-workspace). The rest of what a cycle left goes too: the
dispatcher's poll removes an issue's last workspace at once, where it is on record as the
one of the last start and else sets it aside, when the issue's
own read that poll says it is closed, since a closed issue never resumes, but
never in the poll that stops its cycle. Otherwise they go once the issue was
read open and no cycle has run on it for `TEHAS_WORKSPACE_KEEP_DAYS` days (7 by
default), three issues a poll at most, and each removal is logged. An issue the
poll could not read, or did not read, is never taken as closed: what it left
stays, however old. An issue the poll could not read is held, and that poll's
log says why it holds it: `skip #N: it could not be read this poll (...)`. An
issue that was deleted, or moved to another repository, cannot be read again,
so what it left stays until a person removes it with `tehas stop <issue>`. The
folders `~/tehas/work/tehas-<issue>.before-retry.<time>` of such an issue stay after
that too, since the poll passes such an issue by: remove them by hand.
With them go
what the cycle left outside its workspace: the agents' transcripts in
`~/.pi/agent/ensemble-runs/issue-<issue>`, the console
`~/tehas/live/console-<issue>.txt`, and the transcripts of the issue's planning
session, `~/.pi/agent/ensemble-runs/plan-<issue>`. An issue whose workspace is
already gone loses those three on their own, on the same rule: the issue's lock
free and none of them touched for that many days, or the issue read closed. The lock has to be a lock file: as
with `tehas stop`, one that is a link or a directory says nothing about the
issue, and the poll removes nothing of it and says so. An issue the poll cannot
date is kept too, as `tehasbot clean` keeps what it cannot date, and is tried
again on a later poll. Only the names of that one issue go, and the dated
directories of `~/.pi/agent/ensemble-runs` are the runner's, not tehas's, so the
sweep leaves them for a person.

A label or an answer approves the text of the issue as it was at that moment.
If someone other than an allowed labeller changes the title or the body
afterwards, the issue is skipped and the dispatcher's log says who changed it.
Read the new text. Then approve it again: for the label, remove `tehas:ready`
and apply it again; for a retry, answer `retry` again.

### Finishing a stopped cycle

A cycle can finish its change and still stop on something outside it: a flaky
test in a file the change does not touch, a review lane out of disk, the
gate's time bound. A finish works only on a cycle that has stopped, has a commit
of its own in a workspace this host still keeps, and whose issue has no open
pull request of the factory or of an allowed account. A cycle that ended with its pull request open keeps no workspace, so there is
nothing to finish. Where there is, the factory can open what the workspace
holds as a draft pull request with [`tehas-cycle
finish`](/tools-tehasbot#tehasbot-cycle). To ask for that from the
issue, with no access to the host:

1. Write a comment whose first line is
   `<!-- tehas:millwright issue=<n> action=finish -->`, with `<n>` the issue's
   number, and why the failure is outside the change after it. The reason goes
   into the draft's body as written.
2. Within ten minutes, apply `tehas:finish` from the same account.

Who may ask:

- An account in `TEHAS_ALLOWED_LABELERS`.
- [The millwright](#the-millwright), when a person approved a cycle of the
  issue, the body is still the body that person approved, and nobody outside
  the list changed the title or text since. That approval must still stand:
  `tehas:ready` was not taken off the issue since, nor off the epic the
  approval came from, and no comment holds either. While that could not be
  read the ask waits with its label on. A finish that a person asks for asks
  none of this: take the label off and ask yourself, and it runs.
- Anyone else is ignored: the label stays, nothing runs, and the log says
  `ignore #<n>: tehas:finish was applied by '<who>', not an allowed account`.
  So is an ask whose label the events say was taken off since:
  `ignore #<n>: tehas:finish was taken off by '<who>' since it was applied`.

The poll's finish step takes no slot and starts no agent and no cycle. It runs
after the poll's own decisions, at most three asks a poll, and not on a poll
that is paused or that failed. A dry poll says which finish it would run and
runs none. An ignored label does not count toward
the three. The asks of persons come first. When there are more than three, the
time of the poll says which of the others come next, and the last of the three
places goes round among all that are left, so an ask that waits keeps no other
from its turn for good. For each ask it checks the rules above, the
comment (the asker's newest marked one, written in the ten minutes before the
label and edited by nobody after it), and that no cycle of the issue is
running. Then it takes `tehas:finish` off and runs `tehas-cycle finish <n>
--home <home> --repo <repo> --default <TEHAS_BRANCH> --reason <the reason>`.
Taking the label off first means one ask runs one finish.

What comes back on the issue is one comment of the bot's:

- `<!-- tehas:finish issue=<n> result=opened -->` and the draft's URL when
  the finish opened it.
- `<!-- tehas:finish issue=<n> result=refused -->` and the one line of why
  when it did not: no kept workspace or branch, no commit of its own, an open
  pull request of the issue, a branch too large for the host, a new file
  kept with git-lfs, which [a person has to send](/tools-tehasbot#tehasbot-cycle), a host without
  the sandbox image, in which the workspace is read (the line names the command
  that builds it), a rebase that
  conflicts, a cycle still running, no marked comment, or a rule above not met. The label comes off here
  too. To ask again, write a new marked comment and apply the label again.
  The reply points to this section for the marked comment's first line and
  does not quote it.
  The line is the rule's own words, with at most the HTTP status, limit,
  timeout or connection words of what git or gh said. What git or docker said
  is not shown, for it can quote what the cycle wrote: the log names the faults
  of a fixed list that stood in it.

An ask whose label events, comments or approval record cannot be read waits
with the label on for the next poll. Each ask taken leaves one line in
`~/tehas/logs/dispatch.log`, `finish #<n>: opened <url>, asked by <who>
(<label|millwright>): <reason>` or `finish #<n>: refused, asked by <who>:
<why>`, which the MCP server's `factory_decisions` answers as the decision
`finish`. A refusal on a command's failure is preceded by `the finish of #<n>
was refused, the command said: <what>`. That is what the finish itself knows of
the call, such as that it did not end in its time; or the faults of a fixed list
that the command named, as in `Connection refused (rest hidden)`; or
`its own words are not shown`.

### A cycle whose push or pull request GitHub failed

When the last steps of a cycle on the code host fail, the cycle's report records which
one in `~/tehas/state/cycles/<n>.end-failed.json`: the push, the pull request
or the handoff comment. A later cycle of the issue replaces the record, or
removes it when its end failed nothing. A record without its attempt, its
tries or whether the issue was told, or with a field of the wrong type, does
not read: the poll tries nothing on it and `tehas status` does not list it. A
record the report cannot write, or an earlier one it cannot remove, is `ERROR:
the failed end of #N is not on record: <why>` or `ERROR: the failed end of an
earlier cycle of #N is still on record: <why>`, where the why names the file
and the error, and the cycle ends with exit 70 rather than 0: without the
record the poll tries
nothing and `tehas status` shows nothing.

The push and the pull request are made in the cycle's container, so the host
knows of their failure only from the cycle's own result. The record says so
(`"host": false`) and does not tell whose side the failure was on: its
`"adapter": false` says nothing of that here. `why` keeps at most the HTTP
status, limit, timeout or connection words of what the cycle wrote, and
`tehas status` says `its push failed (<those words>)`, with no side named. The
poll finishes nothing on such a record: the cycle waits for an ask with
`tehas:finish`, as `tehas status` says too: `the host did not see the step
fail, so only tehas:finish finishes it`.

The handoff comment is the host's own call (`"host": true`), so its record
tells the side. `"adapter": true` is the code host's: it gave no answer in
time, could not be reached, failed itself, or its request budget was spent.
Anything else, such as a refusal, a missing permission or an issue that is not
found, is the request's own (`"adapter": false`). The poll finishes nothing for
a handoff comment either.

The poll has a finish of its own for a push or a pull request that the host
itself saw fail on the code host's side. No cycle of this version leaves such a
record, so it does not run on a failed push or pull request today. On such a
record it runs the same `tehas-cycle finish` an ask runs, from the kept
workspace, with no ask:

- The first try is at the next poll, each next one at least 10 minutes after
  the one before, 3 tries at most, all within an hour of the failure.
- A try that opens the draft removes the record and comments
  `<!-- tehas:finish issue=<n> result=opened by=poll -->` with its URL. The
  issue keeps `needs-human-attention`, as after an ask: the finish rebased the
  draft's branch onto the default branch and ran no gate after that.
- A try that does not end within 600 seconds is counted. A refusal, whatever
  its words, the third try failed, or the hour over, stops the tries. The
  issue is told once, with
  `<!-- tehas:finish issue=<n> result=stopped by=poll -->`, and the cycle
  waits for an ask with `tehas:finish`. The reply points to [Finishing a
  stopped cycle](#finishing-a-stopped-cycle) for the ask's marked comment.
- The tries stop too when the approval the cycle rests on holds no proof, or
  is by an account that no longer may label: the log says `auto-finish #<n>:
  stopped: the approval its cycle rests on has no proof, or is by an account
  that no longer may label`. The issue is told once, as with the other stops.
- They stop the same way once that approval ended: `tehas:ready` was taken off
  the issue, or off the epic the approval came from, or a comment holds either.
  While that could not be read the finish waits, and no try is counted. The log
  names `tehas:finish` by an allowed account as the way past, the record keeps
  what it waits for as `waits` until that is over, and the issue is told of it if
  the hour passes.
- A cycle that `tehas start` began rests on an approval with the time of this
  host, while a removal and a comment have the time of the code host. On a host
  whose clock is ahead, a finish that no person asked for and a refresh pass over
  a `tehas:ready` taken off, or a hold comment written, in the first seconds after
  the start, as many as the clock is ahead. Hold the issue again after that:
  a hold written later counts.
- Of more than three records that are due, those that waited when a poll last
  looked come after the others, and the time of the poll says which of them take
  the last place, so none keeps another from its turn for good.
- An issue that carries `tehas:finish` is the ask's: the ask runs its finish
  and removes the record, so the finish runs once. A running issue waits, and
  so does one whose own read does not show `needs-human-attention`: a label
  missing from a read is not taken as removed. An issue that is closed, or
  carries `tehas:ready`, `tehas:running` or `tehas:awaiting-merge`, has its
  record removed and nothing runs.

Nothing else is finished on its own: a push or a pull request only the cycle's
own result names, a failure of the request's own, a handoff comment that failed, a failed test, a review or a park still wait for the ask. The
step runs where the ask's step runs, after it, and not on a poll that is
paused or that failed. A dry poll says the try it would make and makes none. Each try leaves one line in `dispatch.log`:
`auto-finish #<n>: opened <url>, try <k> of 3: ...`, `auto-finish #<n>: try
<k> of 3 failed on the code host's side: ...`, `auto-finish #<n>: stopped: ...` or
`auto-finish #<n>: dropped: ...`. `tehas status` lists each record on a
`finish` line, with the poll's next try or why it does not try.

## Planning on an issue

A planning session is a conversation with pi-rukas's planner that ends in a
plan, written onto the issue itself. It runs on the
issue, so you can steer it from a phone. Write your notes on an issue, let the
planner work on them, and build that same issue: the discussion stays in the
comments, and the issue's text becomes the plan. The agent is
not asked to build code, and the awaiting-merge limit does not hold a planning
turn back. Its container has the same access as a work cycle's, token
included, so treat `tehas:plan` as you treat `tehas:ready`. It can start a
build: see [A plan with no open points](#a-plan-with-no-open-points).

An issue is in one flow at a time. Applying `tehas:ready` to an issue with an
open planning session starts nothing until the session is ended. The
dispatcher's log says so.

1. Write an issue that says what you want planned.
2. Apply `tehas:plan`. As with `tehas:ready`, only a label applied by an
   allowed account counts, and it approves the text as it was when you
   applied it. From any other account it is taken off the issue with a
   comment, as `tehas:ready` is.
3. The bot comments that the session has started. Each turn ends in a comment
   with what the planner found. A turn is one run of pi-rukas's headless
   planner and can take many minutes. When it needs a decision, the comment
   ends in a question that lists its choices as numbered lines, the last one
   `End this planning session`, and the label `tehas:question` is on the
   issue. When
   the agent offers more than 20 choices, the first 20 are listed and a line
   says how many were left out; reply to name another one. The end of the
   session and the label come after every turn, whether or not the agent
   asked something. When the agent asks more than one question in a turn, the
   comment lists them all, numbered, with their choices as text: answer them
   in a reply.
   A turn that ends on an issue a person closed in the meantime is dropped: the
   poll reads the state before it posts, and a closed issue gets nothing of the
   turn, its session closes, and one line in the log says
   `planning #N dropped: the issue is closed`. A state the poll cannot read
   holds the post to the next poll rather than close the session on no answer.
4. Answer by replying in a comment: the number of one of the choices the
   comment lists (or its words), or your own words when none fits. A bare
   number names one of the planner's own choices: a question with none takes
   it as your words. The session ends only on the word `end`, the words `End
   this planning session`, or `option:<k>` with the number it is listed
   under. A program
   on the host answers the same way with `tehas answer`, and reads the
   choices with `tehas question` ([the factory API](/api#tehas-answer)). The
   newest answer counts. What industry's workshop writes for a press of Hold,
   Release or the move to the top of the queue is no answer, and the question
   goes on waiting. A Log written in the workshop while the question
   waits is taken for the answer. A box ticked in a comment of before 2.0 is
   no answer, and nothing is said of it; a question open at the move to 2.0 is
   asked again once, in a new comment the old one links to. The next poll that is free
   continues the session with your answer, and the issue carries
   `tehas:planning` while the turn runs. The turn runs as its own unit,
   `tehas-plan-<issue>.service`, and the polls go on meanwhile: cycles start
   as usual, and the turn's end starts the poll that posts its outcome. The
   unit holds `~/tehas/state/plan-<issue>.json.lock` while the turn runs, so
   no poll starts a second turn on the issue, and `tehas status` shows the
   turn on a `plan` line. One
   planning turn runs at a time, so while another runs, your answer waits
   until it ends, which is up to two hours (`TEHAS_PLAN_TIMEOUT`). A
   running work cycle does not hold an answer back. A poll also handles one
   answer or one planning start and then stops, and it does nothing while the
   model endpoint does not list the model.
5. A drafted plan with open points, or one of the cases under
   [A plan with no open points](#a-plan-with-no-open-points), is shown to you
   before anything is written: one
   comment holds its title and spec and lists its open points with the
   planner's proposals, and the comment after it holds the question and its
   choices, among them **Update this issue** when the issue can hold the
   plan whole. Reply with its number to take
   it, or in your own words to change the plan, and
   the next turn drafts it again. Where the plan's `pi-spec v1` block asks for
   something [lean cannot deliver](/new-project#the-spec-block-lean-needs), the
   question says so first, one line for each criterion, or in one sentence where
   the lines would leave no room for the open points. Every turn of a session works on the
   commit the session started on.

   The planner opens each plan with a form of its own: the lines
   `Descriptor:` and `Type:`, and a section `Prior context inventory` that
   repeats the request and the briefs it was given. Tehas takes the form out
   before it shows the plan. What the inventory holds from elsewhere stays,
   and so does the rest of the plan. Your request in the block tehas had the
   planner place stays as the session handed it over, even when it is an
   earlier plan in that form: word for word, but for what the mask of secrets
   changed, the invisible characters it drops and a `<!-- tehas:` marker,
   broken as in the rest of the plan (see
   [Planning a parked issue](#planning-a-parked-issue)). The sentence after
   `Descriptor:` stays where the plan says it nowhere else, with a backslash
   in front where it would read as a code fence, so it cannot hold the rest
   of the plan. A plan whose form looks different, or
   that has no criteria, is left as the planner wrote it, and the checks
   below refuse it.
   - **Update this issue** makes the plan, exactly as shown, proposals
     included, the issue's title and text, and ends the session. No
     container runs for it. The bot's last comment says so and holds the
     text the plan replaced, folded. The plan is written with the bot's
     token. A plan whose own title or text says nothing of the issue is
     refused instead: the issue keeps the text it holds, the session stays
     open, and the bot's comment names the rule the text failed, masked of
     tokens, keys and the host's private addresses as the planner's other
     words are. Reply to change the plan, and the next turn drafts it again.
     A `pi-spec v1` block the issue holds stays at the top when the plan
     brings none. A plan the issue cannot hold whole, over 40,000
     characters with that block, or with a title over 256 characters, is
     never written, so no cut can take its end: the question does not offer
     **Update this issue** for it, says why, and asks for a shorter plan or
     title, and a tick of an older question is refused with the same
     reason. Where the issue's own block leaves no room for any plan, it
     says so: make the block shorter and plan anew. A plan that could not be written, for example because the
     code host was out of reach, is kept, and each poll tries again until it
     is on the issue. If you change the title or the text before that, your
     words stay and the bot says that the plan was not written.
   - A plan the checks of the issue's text refuse is not offered at all: the
     comment still shows it, and the question names the rule it failed and
     lists its open points, with no choice but **End this planning session**.
     Besides the checks under [A plan with no open points](#a-plan-with-no-open-points),
     a plan is refused whose text has lines that end in `[context param]`,
     the request or the briefs echoed back, or whose Acceptance criteria are
     pi-rukas's placeholder for none ("derive the testable outcomes from the
     investigation findings"). Reply to change the plan, or end the session.

   After **Update this issue** nothing is started on its own: read the plan and apply
   `tehas:ready` to the issue you want built. The label approves the text as
   it is when you apply it. A `tehas:ready` from any account outside the list,
   the bot's included, is taken off.

### A plan with no open points

A `tehas:plan` session from an allowed person that drafts a plan with no open
points needs no answer. The bot makes the plan the issue's title and text, as
**Update this issue** does, ends the session and starts a cycle. The cycle is
credited to you: your `tehas:plan` approved this build, so apply it only to
what you would apply `tehas:ready` to. The plan is not shown first, and no
person reads it before the cycle starts. The pull request still waits for a
person. To stop the cycle before it starts, take `tehas:ready` off.

The session asks, as in step 5, when:

- the plan has an open point, or is too long for the issue to hold whole,
  which the `pi-spec v1` block that stays at the top of the issue counts
  towards, or has a title over 256 characters. The question then does not
  offer **Update this issue**, says why, and asks for a shorter plan or
  title; nothing is written and nothing starts;
- `tehas:plan` came from the millwright, or the millwright answered in the
  session;
- the label events do not name the allowed account the session is on record
  for, or cannot be read;
- the issue is closed or carries `tehas:ready`;
- the plan links an attachment the issue's text did not;
- the checks of [the text of an issue](#1-write-an-issue-tehas-can-build)
  refuse the plan's own title or text: a title of nothing but a prefix, a
  word said twice, a title that only names the issue it plans
  (`feat: Plan issue #608`), the planner's brief copied as the plan, a text with no
  line of the issue's own in it, lines of the planner's context echoed back
  with `[context param]`, or placeholder Acceptance criteria. The session is not ended and no cycle is
  credited, so a reply that changes the plan is the only answer that moves it
  on.

The poll logs `planning #N asks:` with the reason.

The bot's `tehas:ready` counts only on the record the poll wrote for that one
issue, `~/tehas/state/plan-start/<issue>.json`: the account and a sum of the
title and text. No container is given that directory, and nobody can write it
from the code host. The poll that starts the cycle checks the label events again, and
any change to the title or text since the plan was written, by anyone, stops it.
So does `tehas:ready` taken off and applied again. The bot then takes the label
off and says why, and you read the plan and apply `tehas:ready` yourself. All
the other checks of a start apply, and a start spends the record.

pi-rukas's record of a session is kept on the host, in
`~/tehas/work/<name>-plan-<issue>.keep/plan-sessions`, and carried into each
turn. If it is gone, for example after the host was rebuilt, the session cannot
go on: the bot ends it and says so. Apply `tehas:plan` again to start a new session.

Only answers from allowed labellers count, and the millwright's within its rules
(see [The millwright](#the-millwright)). A reply counts only if
its author is an allowed account and, when it was edited, its last editor is
too. Replies from others are ignored. Only the question the session is waiting
on counts, which is the one whose id the host has on record. Any other
question, older or newer, takes no answer. An answer runs a turn only while
the adapter says the issue is open: on an issue closed since the turn that asked,
a reply does nothing.

Where the instance gives a cycle the images an issue links
(`TEHAS_WORK_IMAGES=on`), a planning session is given them too, by the same
rules, once at its start. The bot says what it fetched, which it left out, and whether the session was shown
them. If one cannot be fetched, no session starts and the bot says so, except
in a private repository: the code host gives the factory no file there, so
the link is left out with that reason and the session starts. A reply
can carry an image too: the next turn adds the images the reply links to
the session's, by the same rules and limits, and tells the agent their
names. What it leaves out the bot says. If one cannot be fetched, the turn
does not run, and the bot says so; reply again to run it. The planning agent
is shown the images when the sandbox image's label says its pi-rukas reads
them. See [Attachments](#attachments).

What the agent writes in the bot's comments is posted on the issue. On a
public repository that is public. Secrets and private network addresses are
masked there, as on the dashboard, and the mask catches accidents only.
Do not put anything in the issue that should not be public.

If you answer a planning question and nothing happens, the labels may be
missing from the repository. The bot finds its questions by `tehas:question`,
so without that label the question is posted and a reply to it does nothing.
Run `tehas labels` on the host, as described in [Commands](/tools).

While a question waits, the factory works on other issues. A session ends
when you answer `End this planning session`, when an answer arrives after
`TEHAS_PLAN_MAX_TURNS` turns (20 unless the instance says otherwise) have
run, or when the issue is closed or loses `tehas:question`. The first two
remove the factory's labels from the issue, `needs-human-attention` included,
and say so in one comment. To plan again, apply `tehas:plan` again. A session
ends on a lost label only when the issue's own history says `tehas:question`
came off, and the poll's log says so:
`planning #N ended: its question label was taken off by hand`. Where that
history is longer than the adapter reads, the poll goes by the issue's labels:
the session ends once `tehas:question` is off them, and the log says so first:
`WARN: the history of marks of #N is past what the read holds, so its planning session ends on its labels, which carry no question mark`.
A session whose issue never carried `tehas:question` is not ended by
tehas: a person ends it by closing the issue. One whose issue the poll could
not read stays open until a later poll reads it.

If a turn does not finish, for example because the host restarted, the bot says
so in a comment that names the log, and the issue gets `needs-human-attention`
next to `tehas:question`. Reply to run the turn again with your reply as the
next message. That holds for a first turn too, when it failed after its
session had come into being, for example by running out of time. If a first
turn fails before that, or is cut off by a restart of the host, there is no
session to continue: the bot says so, the issue gets `needs-human-attention`,
and you apply `tehas:plan` again.

The bot (the app's login) is never one of the allowed labellers. If it is listed in
`TEHAS_ALLOWED_LABELERS`, the dispatcher stops with an error rather than let
the bot approve its own work: every poll reads its own login first, before it
reads a label or changes one. A poll that cannot read its own login stops
there and does nothing else. A cycle acts as the same login from inside its container, so there is no second account to refuse.


### The dispatcher in Rust

Every poll is `~/tehas/libexec/tehas-dispatch poll`, handed to it once `console run`
has checked the settings and the checkout. A file that is no program counts as
not installed, so an empty one is not a poll that exits 0, and either way
`tehasbot dispatch` stops with exit 78. The poll checks the model keys before it
acts. `tehas help dispatch` is the whole of the rules. A poll
is, in order: the lock, the
snapshot of the queue (the open issues that carry a label of tehas, read on
the board in pages of 25, with the epics they are parts of and those that
`tehas start` approved or that a refresh, a finish in doubt or an owed retry
names, read by number; up to 100 changes since the last poll,
for the titles that ask for the `epic` label,
beside the closed issues that still carry the running mark, the repository's
marks and, when asked, the issue types on the tickets, and the open pull
requests on the code host, and the repository's own name with one call
so a rename is noticed;
the adapter can answer a large page with an issue's
label events left out or cut short, so an issue whose labels and timeline
disagree (one it carries whose newest event in the timeline is not an
application, or that has no event at all) has its events read on their own;
so does a candidate whose newest `tehas:ready` or `tehas:blocked` on the page is
no newer than the approval its last cycle started on, since that start took the
label off and a timeline cut right after it still ends on an application;
an issue the page gave no timeline at all is always
read again, and the only label the queue does not ask about is `tehas:running`,
which the bot applies itself and whose park rests on the lock file rather than
the timeline), the decision, the actions,
and the end every
poll that held the lock has. Each write to the code host goes through the state
store's action journal first, and a poll begins by settling the writes a poll
before it left open there: each is read again on the code host and recorded as done
or as not done, and never made again. A write that timed out, that the adapter
answered with a 5xx, or whose connection broke after it was made, may have
reached the code host: its row is left open as
`unknown`, the log says `may have been made`, and the next poll reads it the
same way before anything is sent again. A write that read does not find may
still land until the adapter's settle time is over, ten minutes where its
manifest names no `settle_seconds`: the row stays open, one `journal:` line
says so once, and a comment, an edit or a merge is not sent again until a
later poll settles it. A label may be sent again at once, and is recorded as done only
by a read after that time, as somebody else may have put it on. One that would
undo a lost change waits until that is settled: the poll says once what waits
and until when, such as a start, and does not count that as a failure. Two
edits of one item wait for each other too. A plan is written only over the text
it was made from: when the title or the text was changed since the session read
it, the session ends, and a note on the issue says so and what to do: apply
`tehas:plan`, and a new session plans the text as it is. A session begun before
the update to this release, or by a poll that died as it began one, ends the
same way, for no record says which text it read. Where the write of the plan
got no answer and the text was changed before a poll looked, the note says that
it is not known whether the plan was written. A poll that cannot read which
writes are open writes nothing to the code host and says so. A pull request
that waits for its merge keeps `tehas:running` beside `tehas:awaiting-merge`
while the running label's own lost write is open; the
poll takes it off then, and parks nothing. Each row names its write by a kind,
which the poll's `journal:` lines quote: the refreshing mark on and off a pull
request is `change-mark` and `change-unmark`, which 1.x wrote as
`refresh-begin` and `refresh-end`; a row of the old words left open by the
update is settled as before. What the read finds decides the write
when the poll decides it again: found done, it is done and not sent (a park
tell or a hold's note is then on record as said); not found, it is abandoned
and the poll sends it once; a read that failed leaves the row open and the
write is not sent that poll. An edit of an issue's text, such as a plan
written onto its issue or a cycle's note, is found done only when the body
is the text it wrote: a title the plan kept does not count. A read of the adapter that failed on a bad
minute (a 5xx or its bound) is tried once more after a short
wait, at most six times a poll; `tehasbot status` and `console tidy run` follow the
same rule for their reads. A bare 403, one that names no limit, is a denial and
is not tried again: the next poll asks again. A read that still failed is a line that names gh's
error by words of a fixed list only (`HTTP 502`, `rate limit`, `timed out`),
the words of a limit before any status, wherever gh printed them. A 5xx, a
time-out or a reset beats the limit's words, because a write may have been taken.
It goes on `~/tehas/state/adapter-failures` as a fixed line in tehas's words
for its kind (`the adapter failed with a server error`), the record of the last ten
minutes that health counts: three or more warn, and `tehas status` prints an
`adapter` line. A read that still failed ends the poll where a decision rests on it, as before the retry.

The bash poll is gone. `TEHAS_DISPATCHER=bash` in `instance.env`, or any value
but `rust` and blank, is exit 78 until the line is taken out.

What follows from that shape:

- A poll systemd stops with TERM ends without its cost record and tidy; the
  next poll's tidy covers it.
- The open planning sessions are read once, with the queue.
- A closed issue is not in the query, so the poll says nothing of it.
- A paused poll reads the queue and what its clean-up needs, and no more: not
  the comments, parks, approvals and blockers of the issues it would decide
  on.
- An open issue marked `tehas:planning` with no planning session on record
  gets `needs-human-attention` in place of the mark and a comment that says
  to apply `tehas:plan` again, as an issue marked `tehas:running` with no
  cycle does. The adapter can make a label change and still answer it as failed:
  the poll then takes its turn back, and the mark would stay with nothing
  behind it. The issue is read again first.

### A write that waits for a person

The poll settles a write whose answer was lost by a read of the code host. Some
it cannot settle, though the read did not fail and began after the settle time:

- a merge whose pull request was then merged at the same commit into another
  base branch than the merge named: it may be that merge or somebody else's;
- a comment, when one with the same text is there by an account the code host
  does not vouch for as the factory's. Anybody can post such a copy;
- a comment on an issue or a pull request with more than 100 comments, which is
  more than a read takes;
- a write to an issue, a pull request or a comment that is not there any more;
- a write of a kind, or in a form, that this release cannot read, and a write
  a 1.x release left open.

Each poll then says so in `~/tehas/logs/dispatch.log`:

`WARN: the journal's action 12 (change-merge-as on #9, 700s old) waits for a person: ... Look at https://github.com/acme/widget/pull/9 first. ...`

12 is the action's number. The number of the pull request or the issue is the
one after `on #`, here 9, and the line gives the address of its page. The polls
go on reading, and settle the write themselves when they can.

Look at that page first. For a merge: whether it is merged, into which branch,
at which commit and by whom. It is made only if it was this merge: the
factory's account merged it, at the time of the lost call. Where the line says
`asked in a session of` a login, a dev session on that person's token asked for
it, and it is made only if that person's account merged it. For a comment: which
account wrote it. It is made only if that is the factory's own account. Then
type one of the two, or nothing:

| What you saw | Type |
| --- | --- |
| The write is there | `TEHAS_HOME=~/tehas ~/tehas/libexec/store journal-settle --action 12 --made` |
| You looked, and the write is not there. **The poll may then send it again**, but never a merge | `TEHAS_HOME=~/tehas ~/tehas/libexec/store journal-settle --action 12 --not-made` |
| You are not sure | Nothing |

The poll's line prints both commands with this host's paths. Neither command
writes to the code host: the issue and the pull request stay as they are. The
next poll closes the action by what you typed. After `--made` it does not send
the write again. After `--not-made` it decides the write anew from what it
reads, and sends it if it still wants it. A merge it never sends: a container's
session asked for it, and that session, or a person, has to ask for it again.

A wrong `--made` loses the write: the text of a closing note is then gone for
good, because the factory keeps it only while the note may have to be sent
again. Until the next poll, about a minute, you can take either word back: type
the other command, and the last one stands. Once a poll has acted on your word,
the command refuses. An action a 1.x release left open is closed as you type,
and that cannot be taken back.

An action you leave open costs the line in the log, and the poll does not send
that same write again. Nothing else waits for it: starts, approvals and other
writes go on. Two cases cost more. While it is a merge, no container's merge of
that pull request is sent: `tehas-forge` says that an earlier merge may have
been made and ends with 7. A `tehas dev` session prints a line with the
action's number on its own terminal, and no file keeps that line; once a poll
has said the action, its number is in `~/tehas/logs/dispatch.log`. A person can
still merge it in the browser. While it is the question of a park, the issue
stays parked without that question and keeps its `tehas:running` label. After
`--made` the park goes on, but a reply to the question does not count, because
the factory does not know its comment. To start the issue again, apply
`tehas:ready`, or run `tehas start <issue>` on the host. Both work while the
action is still open, too, and need no change of the text. `tehas answer` finds
no question then and ends with 3. The same holds when a wrong `--made` for such
a question is past taking back.

A closing note or a park's question that no read can tell of, and that has no
open action, is tried for a day. Each poll says so in the log, and then drops
it with a line. `tehas status` shows it as `owed` until then. Where it was a
park's question, `tehas:ready` or `tehas start` starts the issue again.

The command refuses what the factory can still settle, says which it is and
when to come back, and changes nothing: a number that is not on record, an
action that is settled or was never sent, one whose cycle runs, one while a
poll runs, one that may still land, and one that no whole read has judged yet.
A second command typed at the same time waits for the first, ten seconds at
the most. It ends with 0 when your answer is on record, 1 when it refuses, 64
when the line is typed wrong and 78 when the state store cannot be used.

### Planning a parked issue

A parked issue is not held back: `tehas:plan` from an allowed account starts
the session there too, and the start takes `tehas:question` off, as a
`tehas:ready` cycle start does.

Every planning session gives the
planner the issue brief, `~/tehas/lib/issue-brief.md`, after the issue's
text. It says what a plan must be, since it may become the issue's own text:
grounded in the code first, its files by exact path, acceptance criteria that
say what can be seen to happen and ask for a test only beside the source, what
is out of scope, decisions and not options,
nothing under `.github/` or `.pi/`, and no inventory of the request. Its title
starts with its classification as a conventional-commit type, `feat:`, `fix:`,
`chore:`, `docs:`, `test:` or `refactor:`, keeping one the request already
has; pi-rukas gives the cycle's pull request the same type, where a title
without one becomes `chore(work):`. The issue's title is handed to the planner
as what to plan without its type (`feat: `, `fix(dispatch): `), so the drafted
title does not carry it twice, and the type goes to the planner as its own
`--type`: `feat` is a feature, `fix` and `bug` a bug, `chore` and `refactor` a
chore, `research` a spike and `EPIC` an epic. A type with none of these
(`docs:`, `perf:`) leaves the planner to read the kind of work from the title's
words, as a title with no type does. A planner image that takes no `--type`
keeps `chore`, `refactor`, `research` and `EPIC` in the title, where it finds
them. When the issue's text has a `pi-spec v1` block
with `criteria` and no Acceptance criteria heading of its own, the planner is
also given those criteria under `ACCEPTANCE CRITERIA:`, one bullet each, which
is where pi-rukas reads the request's criteria from: it reads none inside the
block.

The brief also keeps a plan to what one cycle finishes: one behaviour change,
about one or two code files and at most one manual page. When a
request is larger, the session says so, proposes the parts and asks which comes
first. While that question is open, no cycle starts. File the other parts as
issues of their own before you reply with the one to plan: a plan for it with
[no open points](#a-plan-with-no-open-points) starts a cycle at once, and its
pull request closes this issue, the one that lists them under **Later parts**.

The planner judges the size, so a plan can still be too large. If it waits for
your answer, reply that it is. If it had no open points, take `tehas:ready` off
before the cycle starts, then apply `tehas:plan` again.

A session files no issue of its own: its plan becomes this issue's text by
**Update this issue**, or you copy it from the comment.

When the planner of the sandbox image takes a layout and the original request
(pi-rukas 3.2.0 and later), a session gives it both. The layout is built
into tehas from `lib/plan-template.md` of its source, and is never read from
your repository: the contract and your request as you approved it come first,
each folded, then the plan in plain sentences. Your request goes in word for
word, but for the invisible characters the mask drops, from a file the dispatcher writes when the session is approved, with a
hash that the contract names. Both files stand in a folder of the turn's own
beside its workspace, which the turn's container is given read-only, so files
of the same names in your repository are left as they are. Where the mask of
secrets changed your request, the turn says so, without the value, also when
the plan has no open points; a dropped joiner inside an emoji is no secret. A request
too long for the planner to keep is left out, and the layout still applies.
When the planner refuses the layout, the session ends its turn with a comment
that says so, and no plan is written; the layout and the image then do not
match, so update both. With an older planner a session plans as before.

The check that refuses a plan which echoes the planner's brief or holds its
placeholders reads the whole plan except your request in the one block tehas
had the planner place: the block whose id and hash are those of the request
the session handed over, and whose text matches that hash. Your request may
quote an earlier plan and still be kept. A second request block, a block with
another id or hash, and one written inside another block or a quote are read
as any other text of the plan.

After a plan is written onto the issue, tehas reads the issue back. The plan
counts only when the issue holds it as it was written, with its request block
matching its hash and named by the contract; tehas notes the plan as written
only after that read, and a poll that stopped in between reads back first.
Otherwise the issue holds no plan: nothing starts from it, tehas writes nothing
more onto the issue, and the comment that ends the session says what was found,
quotes the text the plan replaced and asks you to put it back before you apply
`tehas:plan` again. When somebody edited the issue between the write and the
read, that edit stays as it is and the comment says so. When the plan reads
back whole and its request block holds your text, the comment that ends the
session points at that block, with the old title, instead of quoting your text
again. A plan with no request block reads back whole too; its comment quotes
your text.

### An issue that is not one cycle's work

A cycle that parks at explore as `intent-park` with the reason
`underspecified` or `too-large` waits for a person, over every later poll. Its
comment says what to do:

- `underspecified`: add a `## Acceptance criteria` section to the issue, or
  say concretely what should change. `tehas:plan` drafts such a text for you.
  Then answer the park with a retry, or apply `tehas:ready`.
- `too-large`: split the issue into smaller issues, each for one cycle, one
  behaviour change with its tests, and apply `tehas:ready` to those you want
  built. `tehas:plan` proposes such parts for you and plans one of them.

### An issue that carries tehas:refine

An issue may carry `tehas:refine`, `tehas:refined` or `tehas:replaced` until
3.0. None of the three starts a session, `tehas setup` and `tehas labels` make
none of them, and tehas takes none of them off an issue.

An open issue that carries `tehas:refine` gets one comment that says so and
names what to use: `tehas:plan`, or smaller issues. It also says what the
label holds and what starts once it is off. It gets no second one,
whoever comments on it, edits it or puts the label on again. A paused factory
says it after the resume.

While `tehas:refine` is on an issue, no cycle starts there by `tehas:ready`,
`tehas:blocked` or `tehas start`, and none is started again after an outage of
the model's provider. The log says `skip #N: it carries tehas:refine, so until
a person takes the label off no cycle starts on it by tehas:ready,
tehas:blocked or tehas start, or again after an outage`. The label and the
approval stay, so the cycle starts at the first poll after you take
`tehas:refine` off. An answered retry of a park, a refresh and `tehas:finish`
work as on any other issue.

So look at what waits before you take the label off:

- Where you want no cycle, leave `tehas:refine` on.
- Where what waits may start, take it off.
- To take back what waits, take `tehas:ready` or `tehas:blocked` off, and an
  approval of the host with `tehas start <n> --clear`. The start again after an
  outage has no such command: it waits as long as the label is on.
- For a plan, apply `tehas:plan`. The session opens with `tehas:refine` on or
  off. Take `tehas:refine` off when a cycle may start: until then a finished
  plan with no open points waits too. Taken off before the session is open, it
  lets start what waits.

On 2.3 the label holds no `tehas:ready`: with both on an issue there, take
`tehas:ready` off where you want no cycle.

An open planning session that is not one of `tehas:plan` ends at the first poll
after its running turn. It is never turned into a session of `tehas:plan`. One
comment on the issue says that it ended, links what it filed and says where its
draft is. It holds what is on no other comment yet: the last turn's words, its
question, and an answer that no finished turn used. They share the room of one
comment, and what it cuts it says is cut. For a draft that is longer than a comment holds it also names the file of
the runner's answer, `~/tehas/logs/plan-<issue>-<time>.json`, where that file is
on the host. Where **Update this issue** was chosen and is not on record as
done, tehas does not do it: the comment asks a person to look whether the issue
holds the plan.

The issue gets `needs-human-attention`. A `tehas:ready`, a `tehas:blocked` and
an approval of `tehas start` that waited behind the session come off, and the
comment names each: to start a cycle, apply `tehas:ready`. That label also lifts
[a hold comment](#a-hold-comment), so look for one first.

What still waits on the issue to go on by itself does not go on either, and the
comment names what there is. A start again after an outage and a refresh may be
given up earlier, by a poll while the session's turn runs: the comment does not
name that one, the log does. What the comment names:

- the start again after an outage of the model's provider: apply `tehas:ready`;
- a refresh of its pull request that was asked for: ask again with
  `tehas refresh --pr N`. None is made on an approval by a comment: there a
  person resolves the conflict;
- the finish of a cycle whose push or pull request failed on the code host's
  side: [ask for the finish](#finishing-a-stopped-cycle);
- the question of a parked cycle that got no answer from the site: apply
  `tehas:ready`.

A refresh or a finish that is asked for after the end goes on as on any other
issue. That is the end of a session. The label `tehas:refine` alone holds
neither of the two, as said above.

If the end stops
half way, the next poll goes on with it. What you gave after the comment then
stays. A label or an approval that came before the comment and is not named in
it, or a label whose time the issue's record does not show, comes off too, and a
second comment names it. Where that record never shows the time, a label you put
on again after the second comment can come off once more with no comment. Where
the code host's answer to the comment was lost and this host's clock is more
than a minute ahead of the code host's, tehas does not find its comment and
makes it once more: a label put on between the two comes off then. So
look at the issue when `needs-human-attention` is on it: if `tehas:ready` is
gone, apply it again, and it starts the issue as on any other.

On an epic, `needs-human-attention` also holds the sub-issues that
[the millwright](#the-millwright) may start on your `tehas:ready` on the epic:
none of them starts on that approval while the label is on. Take the label off
the epic to let them go on; where the millwright's own `tehas:ready` came off a
sub-issue meanwhile, it has to go on again. A sub-issue with an approval of its
own is not held.

## Pause and resume

One switch stops the factory: this host's flag.

**`tehas pause [--reason TEXT]`** sets it: a flag,
`~/tehas/state/pause.json`, holding who set it, when and why, in a file only the
account that ran the command can read. It asks the adapter nothing, so a host can be
paused when the adapter cannot be reached. `tehas pause` again succeeds and keeps the
first flag, except over the update's hold of a failed carry read: there it
writes a flag of the operator's own, which no later read lifts.
**`tehas resume`** removes the flag, and the name the flag is written
through with it. It asks the adapter nothing.

While the flag is set the poll starts nothing: no cycle, no planning turn,
no answer to a planning question, no retry by an answer. A cycle already running
finishes, and the poll still gives up work that is finished: it stops a cycle
whose issue is closed or whose pull request is merged or closed, stops one nobody
has heard from, and clears an issue marked `tehas:running` with no cycle behind
it. A paused factory therefore keeps no slot and no model time for work it has
already done.

A pause is no stop of every write. Each poll still ends with its tidy, which takes
[the state labels](#3-what-happens-next) off closed issues, also those that another factory
or a person left there, and gives `tehas:shipped` to those a merged pull request closed. `tehas dispatch
--dry-run` says what the next poll of a paused factory would write, and [what it cannot
know](/tools-dispatch#tehas-dispatch). For a factory that writes nothing to the code host,
see [Read-only](#read-only).

`tehas status` prints one line for the flag, with when it was
written and why; the dashboard says the factory is
paused and, while a cycle is still running, that it is finishing that issue.

The reason is written to the flag and shown on pages that may be public, so write
nothing in it that should not be read in public. The account that set the flag is
not published.

## Read-only

With `TEHAS_READ_ONLY=on` in `instance.env` the instance reads its product's issues and code and runs cycles as usual, but writes nothing to the code host: no label, comment, reaction, issue edit, pushed branch or pull request. It is meant for a factory on a developer's laptop that points at a repository a shared factory also serves. One factory writes to a repository: any second one on it is read-only, because the state labels name no factory, so each of two that write would take the other's running cycle for a mark with no cycle behind it. Give each of them an app of its own, because a factory takes a question that its own app posted for its own, and ends a planning session that it has no record of. Off unless the instance turns it on; an instance that does not set it is unchanged.

One setting decides every write tehas makes. tehas installs no `gh` on the host: a `gh` a person runs there, the one an older `bootstrap.sh` left first on `PATH` in `~/tehas/bin` too, acts with their own login and is not held by the setting. The writes tehas makes itself: the dispatcher's and a cycle's, and those of `tidy`, the status run, `tehas labels`, `tehas stop`, `tehas setup`, a planning turn and the preview's notice. Their writer is read-only, so each one prints `read-only: would send TicketNote`, keeps the line in `state/read-only.log`, records no row in the journal and the command goes on. Where the command needs the answer of the write it says that nothing was made: `tehas labels` makes no label, and ends with 1 when a label it pins is missing from the repository. `tehas-cycle finish` and `tehas init-product` say what they would have pushed and push nothing.

A cycle's container is told so too (`TEHAS_READ_ONLY=1` in its environment). Its git pushes to `origin` land in the workspace's own repository, so the push check before a cycle and the cycle's own pushes succeed and the branch stays in `~/tehas/work/<name>-<issue>`; a push that names a URL of github.com fails. Where the `gh` in the container is the one the plugin brings, it refuses every call that may write, by a rule of its own: what reads is a short list (`issue view`, `pr list`, `api` with no method and no field, a graphql query that names no mutation, with `-X POST` or no method, and a few more), and anything else is a write. An `api` call that is not known to write, and that the guard cannot account for word by word, is not run either: one with a flag the guard does not know, for example, or with a header that carries a login. Nor is a graphql query that holds the word `mutation` in its own text, in a string or the name of a field, unless it is seen to be a mutation, which is refused as any write: give such a name as a field, `-F name=...`; and, when `operationName` is given, a document that holds a mutation and does not begin with it is not run either, while one that begins with it is refused as any write. A call it holds ends with exit 64 and a line that says why, so a script does not take its empty output for the adapter's answer. A `gh pr create` it refuses leaves the title, the branch and the body in `.git/tehas-read-only-pr.md` of the workspace. Where the container's `gh` is [tehas-forge](/tools-adapter#tehas-forge) the host refuses each write instead, `gh` says `read-only: nothing was written` and ends with 0, and the host keeps the pull request in `~/tehas/state/read-only/<issue>.pr.md`. The status and the dashboard show it from either place. The token the container is given writes nothing either: its Contents, Pull requests and Issues are read, so a request that passes neither guard, a `curl` to the API or a push to a URL with a user name in it, is refused by the code host. A token kept from before the instance turned read-only is not handed on: the next ask makes a new one. The container of `tehas dev --login` is the exception: it is given the person's own token ([a session that acts as its caller](/tools-dev#a-session-that-acts-as-its-caller)), which tehas does not narrow. Its `gh` and its git are held like a cycle's, and so is every write through its forge.sock, but a request made by other means, such as a `curl` to the API with that token, is not, and writes what the person may write. `tehas update` makes the cycle token and asks it for no push, and says `Cycle token:  OK (read-only: ...)`.

Turn the setting on with no session open: stop each cycle, planning turn and `tehas dev` session that is already running, or wait for its end. Each reads the setting when it starts, and may write until it ends. Behind an upstream its calls through `forge.sock` keep the scope word they began with. On the direct path a cycle's issue writes go on as they began, and a token it was given or lent before the change writes until it runs out; one it asks for after the change may already be one that only reads, but do not count on that. A session with `--login` goes on writing as the person on either path.

The labels that hold the queue are never written, so `tehas:ready` stays on an issue after its cycle starts. The dispatcher keeps each start that worked in `state/read-only/<issue>.json` instead, and starts nothing more on an issue that has one, a cycle or a planning session: a dry run says `skip #7: read-only, and this host started it before`. Remove the file to start the issue again. The next start then also drops the pull request kept beside it. When `state/read-only` is there but cannot be read, the dispatcher's poll ends before any start, and `tehasbot status`, the dashboard's snapshot the poll runs, logs `WARN state/read-only cannot be read` in the dispatcher's log and lists no read-only start in `live/status.json`.

`tehas status --json` says `"readOnly": true`, so a program that starts the factory can confirm it first. The [dashboard](/dashboard) shows "read-only" and a list of read-only results: each start, its branch and workspace, and the pull request it would have opened.

## Limit and drain

A limit caps what this factory starts, until it expires or is cleared. It
keeps a host quiet for a weekend, or leaves the models to another project:

```
tehas limit set --cycles 1 --plan off --for 7200 --reason "the models are busy"
tehas limit                  # what is set
tehas limit clear            # back to no limit
```

`--cycles` is the most cycles at once; `--plan off` also holds new planning
sessions, though an answer to a planning question still
runs. Without `--for` or `--until` the limit stays until cleared. Running
cycles are never stopped. A limit that has expired, or a file that cannot be
read, holds every start until it is set again or cleared, and `tehas status`
says so. Pause is a separate switch: a paused factory stays paused under any
limit.

Before a reboot or a disk change:

```
tehas drain --wait 3600      # start nothing new, wait up to an hour for the cycles
tehas limit clear            # afterwards
```

Drained means no poll can still start a cycle: drain waits for the poll that is
running before it says no cycle is, so a cycle a poll had already decided to start
is counted rather than left behind.

A shutdown without a drain stops the cycles that run. The adapter host stops
after them, so a cycle can still report its end, but only within the time the
system gives the user's manager: 5 seconds on Ubuntu (`systemctl show
user@<uid>.service -p TimeoutStopUSec` says it). What has not ended by then is
killed, and stopping the cycle's container alone may take 10 seconds.

Either way the issue waits for you with `needs-human-attention`, and the
factory starts nothing for it by itself: a cycle that ends in time says so in
its report, and for one that was killed the next poll finds the issue marked
`tehas:running` with no cycle behind it. More time at the shutdown would not
change that. A branch the cycle had pushed stays on the code host, and so does
a pull request it had opened: look for them, then apply `tehas:ready` to
retry. So drain first: that is the safe way, and no setting of tehas starts
such a cycle again.

Most of the time you do not need it. The machine's CPUs and memory change while
it runs, and a hypervisor restart saves the virtual machine with its cycles in
it, so what runs goes on where it stopped: [Resize or restart the
host](/resize) is that, and it names the four changes that still need a drain.
That is a VM host: a factory that is a container on another project's machine
has no hypervisor to save it, so a restart of the machine under it is always a
drain.

A program that drives factories uses the same commands: see
[the factory API](/api).

## Reading what ended

The records of a finished cycle stay on the host. Two commands read them; both
take a cursor, so a program that keeps what it was last given reads each line
once.

```
tehas history                    # what ended, oldest first
tehas history --json --after 1760700000-12-41
```

One line for each cycle and each planning turn, `kind` telling them apart: when
it ran, how it ended, where it stopped, who asked for it. The same lines in
JSON with `--json`. It reads only what the units wrote, takes no lock a running
cycle holds, and writes nothing, so it is safe to run while the factory works.

```
tehas export --after 1760700000-12-41 ~/archive
```

Copies the result, the logs and the agents' transcripts of every cycle since
that cursor into `~/archive`, one directory each. Every
file goes through the console's mask, so a token or a private address that
reached a log does not reach the copy. An export is never written under
`~/tehas`, not even through a link, and the mask catches accidents rather than
everything: an export is still a copy of what a cycle wrote, so where it goes is
still a decision.

## The last 365 days

The factory records every run it makes, with the tehas and pi-rukas versions
it ran, and keeps 365 days of them. One command reads them:

```
tehas analytics copy --to copy.db --json  # a copy of the database, to fetch
```

The copy is for analysis elsewhere; it holds no token, host or address. What
is in it, column by column, is on [Analytics](/analytics).
`TEHAS_ANALYTICS=off` stops the recording, and the command then says so and
exits 78.

## Limits that hold work back

- A limit set with `tehas limit`, when there is one: see
  [Limit and drain](#limit-and-drain).
- At most `TEHAS_MAX_CYCLES` cycles at a time. It is a ceiling, not
  a promise: the dispatcher starts fewer when the slice has no room. With
  refreshes on, refreshes have a lane of their own (see
  [refreshes](#refreshes)) and do not count here. The setting is a whole
  number.
- No new cycle while the host runs short of disk: less than
  `TEHAS_CYCLE_MIN_FREE` (10g by default) free on the file system of `~/tehas`
  or on the one Docker keeps its images on, whichever has less. The poll reads
  both with `df`; space it cannot read is held on as well, and the log says
  `holding: <n> GiB free on the disk, under TEHAS_CYCLE_MIN_FREE=<value>: no
  cycle starts` or `holding: the free disk space could not be read: no cycle
  starts`. Neither figure is ever taken for the other: when `df` answers
  nothing for one of the two file systems, the poll holds rather than guess.
  Running cycles are not touched, and a planning turn is not held, so
  what the host already works on finishes; only new cycles wait. On 2026-10-20
  a host's disk filled and every running cycle died, which is why the check is
  there. Previews have their own, lower, bound in `TEHAS_PREVIEW_MIN_FREE`.
- Room in `tehas.slice`, the systemd slice every sandbox container runs in.
  A cycle starts only while the slice's memory limit, less what every
  container in it is promised or uses, leaves one more `TEHAS_CYCLE_RESERVE`
  (2g by default). A container counts at its reserve or at what it uses,
  whichever is more, so a dev session, a planning turn and the indexer take
  room like a cycle does. A cycle that has started and has no container yet
  counts at one reserve, also when the slice is empty and systemd has
  removed its directory. File cache and other memory the kernel can take back
  do not count.
- No more containers in the slice than their ceilings fit in its limit: a
  container may use the slice over `TEHAS_SLICE_CONTAINERS`, a quarter by
  default, so four. Every container counts, a refresh, a dev session, a
  planning turn and the indexer as well, and a cycle that has no container
  yet. Room by use alone would let in cycles that are small in their first
  steps and may each grow to their ceiling later; then the whole slice
  reclaims and the kernel kills in the biggest container. So at most
  `TEHAS_SLICE_CONTAINERS` cycles run at once, whatever
  `TEHAS_MAX_CYCLES` says, and a dev session or a planning turn takes
  one of them. The number is a setting of its own, not
  `TEHAS_MAX_CYCLES`: containers that are not cycles would still
  oversubscribe the slice, and on a host with many CPUs the ceiling would
  fall below the reserve. To run more cycles side by side, raise it and the
  host's memory together: 6 on a 64 GiB host gives each container 8 GiB.
  `tehas config set` changes it, or `TEHAS_MAX_CYCLES`, on a running
  factory, and the next poll takes it (see
  [tehas config](/tools-control#tehas-config)). A raise that would lower the
  container ceiling while a cycle runs is refused with 75 and writes nothing,
  because a running cycle sizes its next container with the count it started
  under: run `tehas drain` first.
- No new cycle while the whole slice stalls on memory: `full avg60` of its
  memory pressure above 10 while more than half of the slice is promised.
  Below that the pressure is one container at its own ceiling, which a new
  container does not make worse, so it holds nothing.
- No cycle and no planning turn while the slice is missing, has no limit, or
  Docker cannot place containers in it. `tehas status` then says `warn`. See
  [Troubleshooting](/troubleshooting).
- No cycle, no planning turn and no retry while there are no resources: the
  model endpoint does not answer, or does not offer the configured model, and
  nor does its backup where there is one. The
  dispatcher asks it at every poll. `tehas status` says `warn: No resources`
  and the dashboard says `no resources` until it is back.
- No new cycle and no refresh while the sandbox cannot push. A start whose push check is
  refused leaves `~/tehas/state/push-fault.json` (see
  [the sandbox cannot push](/troubleshooting#the-sandbox-cannot-push)), and
  while that file stands the poll starts neither and logs
  `holding: the sandbox cannot push: <reason> (<login>)` once, so every
  ready issue does not fail the same check in turn. `tehas status` says
  `push      the sandbox cannot push: <reason> (<login>)` and
  `tehasbot health` fails the page with it, so the host says it without anyone
  reading the log.
  Once the file is ten minutes old the poll starts a push probe,
  `tehasbot push-probe`, as `tehas-push-probe.service`. It belongs to no issue
  and spends no cycle. It runs the dry-run push a start runs: it asks for the
  cycle token of the adapter's app as a start does, and pushes from a fresh copy
  of the product checkout under `~/tehas/state/push-probe`, which it removes
  after. The poll never holds that token. A probe is started only when something
  waits for it: not while the factory is paused, or nothing is ready or approved
  and no refresh is asked for. A probe that passes takes the file off and asks
  for a poll, and the queue and the refreshes go on. One that is refused writes
  the fault fresh, and the ten minutes begin again. When the host cannot ask at
  all (no sandbox image, no cycle token, docker or its daemon not there), the
  file stays as it is, the poll logs `WARN: the sandbox could not be asked
  whether it can push, see ~/tehas/logs/dispatch-push-probe.log`, and the next
  poll asks again. Running cycles and planning turns are not held.
- With `TEHAS_WORK_IMAGES=on`, no cycle for an issue whose text links an
  attachment while the model does not read images. The dispatcher asks the
  model with a one-pixel image only when such an issue could start now, at
  most once a poll. The issue stays queued, the log says `hold #N: ...`, and
  issues without images start as usual. A planning turn is not held by it.
- No cycle for an issue whose text says a file goes there (`SCREENSHOT GOES
  HERE`, `IMAGE_GOES_HERE`, `the image goes here`) while its text links no
  attachment at all. The instance giving a cycle images or not makes no
  difference: either way the cycle would be given no file and no word of the
  gap, and would spend its explore on a premise it cannot see. The log says
  `hold #N: its text says <the words> and links no attachment, so the cycle
  would be given none`; the issue keeps every label it has and gets no comment,
  because what is left to do is the owner's: attach the image, or write out what
  it shows. A planning turn is not held by it, and neither is an answered retry or a
  refresh held by anything else about it.
- No cycle while the code index is rebuilt. On a host where no cycle runs and
  the branch has moved, the poll that would start cycles starts the index run
  as `tehas-index.service` instead, and the log says `holding: the code index
  is refreshed first`. It takes seconds to minutes. Its end starts the poll
  that starts the cycles. Planning turns are not held by it.
- A slot is never kept by work that is done. Each poll stops a running
  cycle whose issue its own read that poll says is closed, or whose pull
  request, opened by the bot since the cycle began, is merged or closed. The poll reads the bot's pull
  requests whole for this, and the newest of the issue's own branch decides;
  when they cannot be read whole, no cycle is stopped for its pull request
  that poll, and the log says so. It is stopped as stopping its unit
  does: the container goes, the lock is released and `tehas:running` comes
  off. The log says `stop #N: <reason>`. A merged one is reported as merged,
  one whose issue was closed only loses `tehas:running`, and one whose pull
  request was closed is parked without the retry choices. What the cycle had not
  pushed is nowhere else, so a cycle stopped this way keeps its workspace, and
  its comment names the workspace it left (`~/tehas/work/tehas-<issue>`) when
  there is one, and says the cycle left none when there is not. tehas removes a
  workspace only when the cycle ends with its change merged, or hands off with
  its pull request open for a human to merge. An issue missing from every list
  the poll read is never taken as closed. An issue the poll cannot read is
  held: nothing of it is started, stopped, removed, finished or written to,
  the log says `skip #N: it could not be read this poll (...)` once, and the
  poll decides the rest. So a cycle is never given up on a guess and holds its
  slot until a later poll can read its issue. An issue whose history of label
  changes, or whose list of pull requests that would close it, is longer than
  the adapter reads is read again, up to 20 such issues a poll: from its labels,
  and with its open pull requests alone. Where that read comes whole the issue
  is not held: its cycle is stopped and its running mark cleared as any other's.
  Where it is cut too, the issue stays held as above, with the same `skip #N`
  line in the log. So it is with the GitHub adapter while more than ten open
  pull requests whose branch is in the repository would close the issue: close
  some, until ten are left, and the next poll reads it. Merging one that closes
  the issue closes the issue too.
  To end its cycle before that, run [`tehas stop N`](/tools-control#tehas-stop)
  on the host, which removes the cycle's workspace too unless you give
  `--keep-workspace`. When the mark went on is
  past what the poll reads, so the end on record is not told as that mark's own:
  such an issue is handed to a person with the note of a cycle that ended
  without changing the label, or never started. Its labels are credited only
  when its own history, read apart, comes whole; otherwise no work starts on it.
  The log says
  `WARN: the board could not read #N whole: it is read from its labels, and none of them is credited unless its own history reads whole`. An issue it cannot read counts
  toward `TEHAS_MAX_AWAITING` only when this host knows a cycle or a pull
  request of it. When the decision itself ends in
  an error, the poll applies only what ends work for a reason it read that
  poll: the stops, the removals of what a cycle left, the closes of planning
  sessions and the removals of containers no cycle holds. Nothing starts, no
  label changes and no comment is posted. The slot is filled on the same poll.
  And a cycle that ends starts a poll at once
  (`tehas-dispatch.service`), so its slot does not wait for the timer. If a
  poll is running then, systemd takes that start as the running poll, which
  may have counted the cycle as still running. So the cycle also leaves
  `~/tehas/state/dispatch.again`, and `tehas-dispatch.path` starts the next
  poll as soon as that one ends. `tehas dispatch --soon` writes the same file
  for anything else that wants a poll. `tehas-dispatch.service` removes the file
  before the poll runs, so a poll that stops on bad settings does not leave it
  to start the next one at once. If systemd still fails the path unit, for
  example at the service's start limit, `tehasbot health` warns
  (`checks.units`, which is `null` when that read did not answer rather than
  empty), and the next `install.sh` resets it and starts it again.
- Nothing else. A new pi-rukas commit runs at full concurrency from its first
  cycle, so a bad one can fail up to `TEHAS_MAX_CYCLES` cycles at
  once. Those issues end labelled `needs-human-attention`, as any failed cycle
  does, and the time limits bound the cost.
- When a poll starts fewer cycles than there are free slots and issues
  waiting, the log says why on every such poll, and `tehas status` shows the
  same line: `holding: <n> of <free> free slots start: ...` when the
  awaiting-merge limit or the slice's room cut it, else the hold that stopped
  all of them.
- Inside a cycle, `TEHAS_WORKSTREAMS` workstreams side by side: 1 by default,
  and more only with one cycle at a time. See [The host](/host).
- No new cycle while `TEHAS_MAX_AWAITING` issues carry `tehas:awaiting-merge`
  or are being worked on. The default is `TEHAS_MAX_CYCLES` plus 2, so
  every slot can be used while two pull requests wait. Unreviewed pull
  requests are the queue you control.
- A self-hosted model endpoint has few real slots per model, so a cycle takes
  a while; the six-pass review is the slowest part.

- No new cycle while the branch is red, when the instance sets
  `TEHAS_BRANCH_CHECK`: each poll asks the adapter for that check on the head
  commit of the branch work lands on, in one GraphQL question: the branch's
  head, its check runs, the workflow runs they belong to and the commit's
  statuses. Where the adapter cannot answer it whole, or refuses part of it, the
  poll reads them one by one, in up to four reads more: up to five calls.
  An app without `actions: read` pays the five on every poll
  ([the permission to read the checks](/adapter-app#the-permission-to-read-the-checks)).
  When it failed, timed out or could not start, the poll starts no cycle, no
  retry and no refresh, and says `holding: main is red at <sha>`, with the
  branch's name and the first 12 characters of the commit. A cycle started
  then would find the gate red on its base and park hours later. Running
  cycles go on. When the check is pending or missing, cycles start as before;
  the log says why it could not tell, once each time that changes.

  When the check cannot be read, or has more checks than tehas reads, what it
  said last decides. A commit that was not red when last read starts cycles,
  so an outage of the adapter does not stop the factory. A red one goes on
  holding while the branch is still at it, and the hold says `red when last
  read, at <time>; not readable since`. The poll then reads the branch's head
  too, one call more. A new commit on the branch frees the hold, and so does a
  check that reads again and is not red. While the head cannot be read either,
  the hold stands until one of the two can be. The red word is kept in
  `~/tehas/state/branch-red.json`, so a restart does not lose it, and another
  name in `TEHAS_BRANCH_CHECK` or `TEHAS_BRANCH` drops it.

The review cap, the new pi-rukas, the room, the pressure, a red branch and a
sandbox that cannot push hold back cycles, and refreshes where the list above
says so. Planning
turns still run. `tehas status` shows the room in its `slice` line, as the
dispatcher's last poll read it, and `tehas dispatch --dry-run` reads it
afresh. A hold is written to `~/tehas/logs/dispatch.log` once, when its reason
changes, and `released: cycles may start again` once when it ends.

### The gate's bound and the cycles at once

How long a check may take, and what a person can set for it:

| The check | Its bound | What sets it | When it is cut |
| --- | --- | --- | --- |
| The gate after the build: `verify.fast`, `verify.roster` and `verify.full` of `.pi/work.json` | 30 minutes for each run of a command | `verify.tierMinutes` in `.pi/work.json`, from pi-rukas 3.0.1. An older one ignores it | The gate's answer is `unknown`. Nothing certifies the change, so the pull request stays a draft and the run is handed back before the last check |
| The last check, lean's `ci` step: it waits for the checks of the pull request, then runs `verify.full` once more | 30 minutes for the wait, as long again for the run, and once more at the base when it is red | `budgets.ci.minutes` in `.pi/work.json` | The run is handed back |
| `tehas check-product --sandbox`, before any cycle: the gates in one container | 1800 seconds for all of them together | `TEHAS_VERIFY_TIMEOUT` in `instance.env` | `FAIL sandbox`, with `did not end within <n>s` and, for a command of `.pi/work.json`, its name |
| The whole cycle | 21600 seconds | `TEHAS_WORK_TIMEOUT`. [More than 21600 gives no more time](/host#time-limits). Near its end a check gets less than its own bound | The run is handed back |
| Silence: no new line in any log of the cycle | 3600 seconds | `TEHAS_WORK_STALL`. Keep it above `TEHAS_VERIFY_TIMEOUT` and above the longest silence below: lean writes nothing while a check runs or while it waits for one | The cycle is stopped as `stalled` |

**A check of more than 30 minutes needs four settings, not one.** With the first alone the
cycle ends one step later:

1. `verify.tierMinutes`, above the longest single run, with a margin.
2. `budgets.ci.minutes`, as much: the last check runs `verify.full` once more.
3. `TEHAS_WORK_STALL`, in seconds, above the longest silence, or tehas stops a healthy cycle as
   `stalled`. There are two. In the gate: the roster runs at the change and can run at its base, then
   come `verify.fast` and `verify.full`, and a red one runs again and once at the base. In the last
   check: up to three times `budgets.ci.minutes`. The defaults make 60 minutes there without a red one,
   which is the whole 3600 seconds. When you raise `budgets.ci.minutes`, for whatever reason, raise
   this too. The simplest is 21600, as much as the cycle has: then only the bounds of the checks and the
   cycle's own limit end one that hangs.
4. `TEHAS_WORK_TIMEOUT`, so that the build, the gate and the review all fit, 21600 at most. Of that
   setting 31 minutes are kept: 8 before the deadline, 15 for the review and 8 for the handoff. When the
   gate after the build starts, **all its runs together** get half of the rest, and one run of the
   roster half of that.

Reckon it before you set them. With 21600 seconds and a gate that starts 90 minutes into the cycle,
all runs together have 119 minutes and one run of the roster has 59. A roster of 45 minutes, at the change
and at its base, a `verify.fast` of 5 and a `verify.full` of 45 make 140, and are cut, though
each is far below its own bound. A red gate can also bring one more round of work and the whole gate
once more.

When the roster's run was green and was the same command as `verify.full`, or ran the whole tree
with the same runner, the gate after the build does not run `verify.full` as well.

**See it beforehand.** `tehas check-product --sandbox` runs `verify.fast`, `verify.full` and
`.pi/smoke-cmd` in the sandbox image, one after the other, and `TEHAS_VERIFY_TIMEOUT` bounds the three together: keep it
above their sum, and below `TEHAS_WORK_STALL`. Run the check with `time` in front while as many cycles run as
you allow. It does not run the roster: run the command of `verify.roster` by hand, with a folder for
`{dir}` and a file for `{report}`, and take its time twice. When one of them comes near 30 minutes, set the
four above, or better do one of these:

- Make it faster: a test runner that uses all CPUs, or a tool that the image lacks, added in
  [the sandbox image](/new-project#5-the-sandbox-image).
- Give `verify.full` the part that a change must pass, and leave the rest to the checks of the
  pull request. Lean waits for those as long as `budgets.ci.minutes` says.
- Lower `TEHAS_MAX_CYCLES`. How long a run takes depends on how many cycles share the
  host: a container's quota is the host's CPUs less one, and busy gates share those CPUs
  about equally, so with fewer cycles each gate gets more.

**A big suite can fill `/tmp`.** In a cycle's container `/tmp` is in memory, half of the container's
limit. Test programs that write much there and run as many at once as there are CPUs can fill it, and
then tests are red for no fault of the change: `No space left on device` in the words of a red test is the
sign. Let the gate run fewer at once. For Rust, this line in the instance's `sandbox.Dockerfile` does it for
`cargo test`; `cargo nextest` does not read it, and wants `NEXTEST_TEST_THREADS`:

```
ENV RUST_TEST_THREADS=4
```

The checks take longer with it, so take their time again and reckon as above.

**See that the settings took effect.** A green `tehas check-product` does not show it: that check reads
no minutes from `.pi/work.json` and does not ask for the version of pi-rukas. Look at two things: that `checks.harness` of
[the health file](/tools-health#tehasbot-health) names pi-rukas 3.0.1 or later, for `tehas update` moves it with
the sandbox image; and that `.pi/work.json` with the new minutes is merged into the branch that cycles
start from, for lean reads it there and nowhere else.

What this repository's own gate takes is measured on [The host](/host#the-gate-under-load).

## Kinds as issue types

Optional. One label says what an issue is rather than where it is:
`tehas:improvement`, a proposal the factory filed. An organisation can use
its own issue type for it instead. Without the setting, the label works
as described above.

To set it up:

1. As an owner of the organisation, add the issue type in its settings,
   under Planning, Issue types: for example `Improvement`. tehas never
   creates it.
2. Map the kind to its type in `instance.env`, a `kind=Type` pair:

   ```
   TEHAS_ISSUE_TYPES="improvement=Improvement"
   ```

3. Run `install.sh`, or wait for the next poll: the setting is read at each
   run.

What changes:

- **improvement**: the dispatcher holds an issue of the type exactly as it
  holds one labelled `tehas:improvement`: the millwright does not start it.
  The label still holds where a person left it, so turning the setting on lets
  nothing start that was held.
- **prototype**: tehas 2.0 removed the kind. A `prototype=` pair still
  loads: every command warns once that it is no longer read and drops it.
  Take the pair out.

A type the organisation does not have fails closed: the poll that reads the
setting stops with 78 before it writes anything,
and the log names the type and the repository. A repository of a personal
account has no issue types, so the setting is not for it. To go back to the
labels, remove the setting; issues keep their types, and a person relabels
the ones that should still carry the label.

## The cleaner

A full disk stops previews and fails clones, and most of what fills it is
something the next build makes again. `tehasbot clean`, from
`tehas-clean.timer` once an hour (the first time 15 minutes after boot),
removes what has not been used for `TEHAS_CLEAN_AFTER` hours, 24 by default:

- the build output of a kept workspace: the directories under
  `~/tehas/work/<name>-<issue>` whose name is one of `TEHAS_CLEAN_DIRS`, the
  toolchain names listed in [Commands](/tools), when git ignores all that is in them, but none
  inside a directory with a dot that is not in the list, and
  `<name>-<issue>.state/cache`, the cycle's copy of the code index. A directory of the
  project's own by such a name stays ([tehasbot clean](/tools-clean#tehasbot-clean)).
  The trees beside the workspace are walked
  as roots of their own: `<name>-<issue>.before-retry.<time>`, the workspaces that
  retries set aside, and the worktrees of a cycle under either. The runner of this host
  makes them in a directory of its own inside the workspace, two levels under its
  root, and that depth is the reach of the listing: a runner that nested them a
  level deeper would leave their build output where it stands, with the log still
  reporting the issue walked. A cycle
  makes its worktrees in the workspace it was given, under a dot-name, and
  leaves them with a clone of their own and that clone's build output under them,
  so the walk of the workspace, which enters no directory with a dot but one that
  `TEHAS_CLEAN_DIRS` names, does not reach them by the default list. A directory that
  holds a repository stays, so a worktree stays under a name of the list too.
  An issue kept only by the tree a retry moved aside - the workspace of the cycle
  that merged is gone - is walked too. A worktree that is a symlink is not walked:
  a link there stands outside the workspace and is left while the roots beside it
  are taken. A kept workspace is never built in again -
  every cycle clones fresh - and the dispatcher's sweep takes the whole of
  it later. A directory that holds cargo's `CACHEDIR.TAG` is taken for build output
  whatever name an agent gave it, on the same terms, here and at a cycle's end. The issue's lock is held while they go, so no cycle starts in it,
  and a workspace touched within the age is left alone, the tree of a retry and
  the worktrees beside it being part of that age rule. Nothing is removed
  under a lock that is not there: an issue whose lock file is gone is left
  alone, because the cleaner cannot tell a finished cycle from a removed lock.
  `.git`, the sources, uncommitted changes, `memory` and `sessions` stay for a
  person to read, and no other directory with a dot is entered. A cycle that ends takes the same
  build output itself, under the lock it still holds, so the age rule only
  catches what a cycle killed before its end left behind. The same run removes
  what a killed cycle left under `TEHAS_SCRATCH_DIR`, whatever its age, once the
  issue's lock is free.
- Docker's build cache of that age, with `docker builder prune`. This is the
  build cache of the whole host's Docker daemon: tehas is one project on one
  host, and the cache of anything else on it is made again too. No image and no
  volume is removed by this step.
- the host's scratch: old files under `~/tehas/tmp/dl` and
  `~/tehas/tmp/node-compile-cache`, old `~/tehas/tmp/analytics-facts.*` files
  an analytics call left when its caller was killed, old
  `~/tehas/tmp/tehas-test.*` directories, and the copy of the sandbox recipe -
  `~/tehas/sandbox/sandbox-uid.Dockerfile`, or its `sandbox-uid.Dockerfile.XXXXXX`
  temporary - that a build killed before its cleanup ran left beside the build
  script. Nothing outside those four directories under `~/tehas`, and nothing
  outside it: not
  `~/tehas/dev`, so nothing under a manual session's `<name>.state` is walked
  for a build-output name. The last step names that tree of its own.
- the build output a manual session keeps, `<name>.state/target` of every clone
  under `~/tehas/dev`, only under `TEHAS_CLEAN_MIN_FREE` and once it has gone
  untouched for `TEHAS_CLEAN_AFTER` hours; above that figure a clone keeps its
  build. It goes only of a clone no session holds: the lock `tehas dev` takes for the whole session,
  `~/tehas/state/dev/<name>.lock`, and the container name `docker ps` answers,
  `tehas-dev-<name>`, both say so, and a docker that will not say keeps the
  build. Nothing else under `<name>.state` is ever named, so the clone, its
  memory, sessions, transcripts, code index, author and images stay. `du -sh
  ~/tehas/dev/*.state/target` says what the sessions hold, and `rm -rf` of that
  path clears one clone's build by hand (see [tehas dev](/tools-dev#tehas-dev)).
- the sandbox image's dated tags before the newest two builds, whatever their
  age, each with its own `docker rmi`: the current build and the one before it
  stay, a `<date>-product` counted with its `<date>`, and so does any tag a
  container or a `uid` tag was made from: a cycle or a preview still running
  from an image keeps it whatever its age. The build's own sweep keeps the same.
- the base image a sandbox build pulled from upstream before the base was built
  on the host, of that age and made no
  container, removed by its own name with `docker rmi`. Nothing else is offered
  to docker: the step never asks for the images that have lost their tag, which
  is how a preview image of `tehasbot preview` and the rollback tag of an update
  stay untouched. Volumes are a person's call. A docker that answers no image
  list, or nothing
  about the host's containers, removes no image: an unknown is never a reason
  to take one away.
- the folder of a finish that was killed, `<name>-<issue>.finish.<pid>` beside
  the kept workspaces, whatever its age, and its container if one is left. It stays
  until docker says that the container is gone. One in
  which the finish or a git of it still works is left alone. The poll's sweep of an issue and `tehas stop` take
  it as well.
- the logs of cycles, planning turns, index runs and reviews in
  `~/tehas/logs` older than 7 days, and the analyst logs an earlier version
  left. The long-lived logs stay: `dispatch.log`, `refresh.log`,
  `review-timer.log`, `preview.log`, `clean.log` and
  `~/tehas/state/adapter-writes.log`. Each one past 64 MiB is copied to a single
  `.1` and emptied.
- the state store's upkeep: a copy a day (see below), and rows past 90 days
  removed with `store prune --days 90`: cycle endings, settled actions of the
  journal, old heartbeats of cycles that have ended, and the cycle and plan
  history of issues whose cycle ended that long ago. Each of those issues keeps
  its last row of each history, so `tehas history` still says how it ended, and
  the issue whose cycle ended without a history row of its own keeps all of them.
  The 90 is `PRUNE_DAYS`, the window `store upkeep` prunes with. A cycle's own
  record stays.

One line per removal and a closing line with the bytes freed go to
`~/tehas/logs/clean.log`, and the same lines are printed, so a run by hand
shows them in the terminal. When the age rule passes, an issue is left alone for
one of two reasons, and the line says which: `kept the build output of #<issue>:
no lock to hold, so
nothing of it was removed` when something was there to remove and no lock was
there to hold it, and `nothing to remove in
#<issue>` when none of its trees held build output at all. Two other lines each
name a reason of their own, one before the age is asked and one because it could
not be answered: `kept the build output of #<issue>: its lock is held`, for an
issue a cycle is running, and `kept the build output of #<issue>: git could not
name the gitdir of one of its worktrees`, for a worktree whose record git no
longer answers for - a stale worktree, a moved clone, or a `.git` file that names
nothing. The second is why a worktree record that went stale keeps an issue's
build output on the disk: the cleaner takes what it dated, and a tree it could
not date is not taken. [Commands](/tools-clean#tehasbot-clean) carries the wording of
all four. A timer run prints to
the journal: what it refuses
to do before it can open the log - settings it will not accept, another run
holding its lock, a state directory it could not make - is in
`journalctl --user -u tehas-clean` and in no log file. The command starts no
work, so the pause flag does not hold it. A step that fails is logged as a
warning, the other steps still run, and the exit status is non-zero.

**To turn it on**, enable the timer, which `install.sh` and `tehas update`
install but do not start:

```
systemctl --user enable --now tehas-clean.timer
tail ~/tehas/logs/clean.log
journalctl --user -u tehas-clean
```

Run it once by hand with `tehasbot clean`, or with `tehasbot clean --dry-run`
to see what it would remove. **To turn it off**,
`systemctl --user disable --now tehas-clean.timer`; a toolchain the cleaner does
not know about is added to `TEHAS_CLEAN_DIRS` in `instance.env` rather than left
unmanaged.

The poll's sweep also removes the lock file of an issue nothing has used for 30
days, three a poll: one no cycle holds, whose last cycle on record ended 30
days ago, or that has no cycle on record and is that old.

### Backups and restore

A state store that is damaged or cannot be read is the first line of `tehas
status`, `store     the state store is damaged or cannot be read (...)`, and its
exit code is then 3. Until a copy is put back no poll starts anything or changes
a label, a cycle that ends says its comments and leaves its labels, so its issue
may keep `tehas:running`. Each poll then ends with exit 78, and
`~/tehas/logs/dispatch.log` has `WARN: the journal's open actions could not be
read (corrupt), so this poll writes nothing to the code host` and an `ERROR:`
line of what the store could not list. The next poll after the restore puts the
labels right.

A plain copy of `~/tehas/state/tehas.db` is not a backup: the store runs in WAL
mode, and the newest rows can be in `tehas.db-wal`. The cleaner makes a
consistent copy once a day with `store backup`, as
`~/tehas/state/backup/tehas-<YYYYMMDD>.db` (mode 0600), and keeps the newest
seven. `tehasbot health` warns (`checks.backup`) when there is none or the
newest is more than two days old, and says when the last upkeep failed and the
store's word for why (`checks.upkeep`). The copies `install.sh` makes before a
migration, `tehas-<schema>-<time>.db`, are kept beside them and never removed.

**To restore** a copy:

```
tehas drain --wait 3600         # start nothing, wait for the running cycles
systemctl --user stop 'tehas-*.timer' 'tehas-*.path' tehas-mcp.service tehas-read.service
systemctl --user list-units 'tehas-*' --state=active   # wait until no service is listed
cd ~/tehas/state
mv tehas.db tehas.db.broken; rm -f tehas.db-wal tehas.db-shm
cp backup/tehas-<YYYYMMDD>.db tehas.db && chmod 600 tehas.db
tehas state check
systemctl --user start $(systemctl --user list-unit-files tehas-mcp.service tehas-read.service 'tehas-*.timer' 'tehas-*.path' --state=enabled --no-legend | cut -d' ' -f1)
tehas limit clear
```

The start names only units that are enabled, so one that a person had disabled stays
stopped. `tehas-mcp.service` and `tehas-read.service` end at once while their setting is off.

Every unit that reads or writes the store is stopped first: one left running
keeps the old file open and goes on writing to it. `tehas state check` must say
`integrity   ok`. The next poll reconciles the labels
on the code host against what the copy holds; a cycle that ran after the copy was
made is not in it.

**To go back to an older release** after an update moved the store to a newer
schema: `tehas update --to <version>` stops, switches nothing and names the newest
copy that version reads, `tehas-<schema>-<time>.db`. Restore that copy with the
commands above as far as `tehas state check`, run `tehas update --to <version>`
again, and only then start the units. What was recorded after the copy was made
is not in it, so there is no way back that keeps it.

**Going back from 2.4 to a 2.3**, stop the server of the read interface first,
and do not start it with the other units after the restore. 2.3 knows neither its
unit nor its command: it would leave its port open, and a unit that is started
there fails every five seconds:

```
systemctl --user disable --now tehas-read.service
```

`tehas update --to <version>` does this itself before it installs a version without
the unit, and installs nothing when it does not work. It installs nothing either while a
server still listens outside the unit, as `tehasbot read serve` in a shell does: it says
how to find that one, and a person ends it. In a shell where
`systemctl --user` gets no answer it goes on only when the unit is not enabled and the
server was never started, which is when there is no `~/tehas/run/read-front`: a server
that waits for the clock opens its port later. Such a server in a shell is not found
where `systemctl --user` answers either, as it has no port yet: end it first, with
Ctrl-C in its shell. It also takes the unit out of
the follow-ups that an unfinished update left, for 2.3 runs no line that names a
unit it does not know. A checkout that a person moves back does neither: run
`tehas update --pending` before that, until it says that nothing is owed.
`~/tehas/read` stays. Before the unit is started again on a later 2.4, run the steps
for a return from 2.3 under [tehas read-cert](/tools-control#tehas-read-cert).

**Going back from 2.3 to a 2.2**, also take away two kinds of file that 2.3 keeps
beside the store. Do it after `tehas state check` has read the older copy, and
before `tehas update --to`, with the units still stopped:

```
ls ~/tehas/state/cycles/*.owed.json    # often there is none
rm -f ~/tehas/state/cycles/*.owed.json ~/tehas/state/journal-waits
```

`<issue>.owed.json` holds a comment or a question of that issue whose sending got
no answer: 2.3 looks for it and sends it again. 2.2 does not read it. From 2.3.1
on a comment is kept with the start of its cycle, and a poll drops one of another
cycle, so what 2.3.1 left there does no harm after a later update. 2.3.0 kept no
start and compares none. Its file, or any file after a later update to 2.3.0
itself, can be taken for one of a newer cycle: an old comment or question comes
up on the issue, and an old reply to it can start a cycle. So take the files away
in any case. What is lost with one is a text that may never have reached the code
host, so look at the issues that `ls` names. `journal-waits` holds what the last
poll said of the writes it waits for. Without it a poll says a line once more, or
waits longer. Where 2.3 goes on with its own store, leave both alone.

**A factory behind an upstream** is taken below 2.2 by its industry, and
`tehas update --to` refuses to do it there: the steps are under
[`tehas update`](/tools-update).

**Going back from 2.2 to a 2.1** takes root once more, after `tehas update --to
<version>` and before the units start. What root's step set up for 2.2 stays,
and 2.1 cannot use it: until root has run the `plugins` part of the older
version, every poll ends with 78 and `the adapter host serves no realm`, and a
restart does not help. `tehas update --to` prints the commands with the names
of this host, in its refusal and again when the version is installed. For the
account `boss`, the repository `acme/widget` and 2.1.3:

```
sudo git -C /opt/tehas fetch --tags origin
sudo git -C /opt/tehas checkout --detach v2.1.3 && sudo /opt/tehas/bootstrap.sh plugins boss --repo acme/widget
```

Then reboot, or run `sudo loginctl terminate-user boss` and log in again, and
start the units. [Root runs its own copy](/bootstrap#root-runs-its-own-copy)
says what `/opt/tehas` is. Going up to 2.2 again asks for root's step of 2.2
again.

### A host that ran 2.3.0-alpha.2

2.3.0-alpha.2 made a state store that no other release makes: it lacks a column,
also after the host went on to a 2.2 release. The 2.2 releases take such a store
and say nothing. This release refuses it, and `tehas update` to it stops with 78
and installs nothing. A host that has put its store back since then, as below,
needs none of this.

Every such host goes to v2.2.2 first, which takes the alpha's store as it is, and
puts the copy back there. The alpha's own update may not take that copy.

**A host that runs from a checkout** has no `~/tehas/current`, and
`tehas update --to` ends with 64 there. The alpha was a tag and never a published
release, so expect this on a host still on it. The step to v2.2.2 is then also
the move to releases. Do steps 1 and 2 of
[Move a checkout host to releases](/host#move-a-checkout-host-to-releases), and
in place of its step 3 read the Adopter action in the release notes of v2.2.0
and do what it asks for before the update: `--check` does not list it here,
since v2.2.2 counts as older than the alpha. Then run `tehas update --to v2.2.2`.
Always name the version: without it the update changes nothing, or can go for a
release that refuses the store.

**A host with a `~/tehas/current`** runs `tehas update --to v2.2.2`, unless it is
on v2.2.2 already.

Do what that update asks for at its end, such as root's step of 2.2. It has
moved the alpha's store to schema 37, still without the column. So put back the
copy from before the update to the alpha. What was recorded since then is lost.
A host has that copy when it came to the alpha from schema 35, which is 2.0, 2.1
or 2.3.0-alpha.1. The alpha refused the store of a 2.2 release as newer. For a
host that began with the alpha, see the next heading.

1. In `~/tehas/state/backup`, find the `tehas-35-<time>.db` that has a
   `tehas-36-<time>.db` with the same `<time>`. With more than one such pair, or
   none on a host that did not begin with the alpha, ask before you go on. Do
   not use a daily copy, a `tehas-36-` or a `tehas-37-` file: each can hold the
   alpha's store.
2. Follow [Backups and restore](#backups-and-restore) as far as `tehas state
   check`, with that file in the `cp` line. The check must say `schema      35`
   and `integrity   ok`.
3. Run `tehas update --to v2.2.2`, also though the host is on v2.2.2 already.
   `tehas state check` must now say `schema      37`.
4. Run the last three lines of the same block: the two that start the units, and
   `tehas limit clear`.

The host may now update to this release.

When step 3 stops with `the store is at schema 35` and `nothing moved`, the copy
is from before the project's id was recorded. Bring the store forward by hand,
with the four values as under the next heading, and run step 3 again:

```
TEHAS_HOME=~/tehas ~/tehas/libexec/store migrate --backup ~/tehas/state/backup \
  --version "$(cat ~/tehas/current/VERSION)" --commit "$(cat ~/tehas/current/COMMIT)" \
  --instance <instance> --repo <owner/name>
```

#### A host first installed at 2.3.0-alpha.2

It has no such copy, and nothing brings its store forward. It starts again with
an empty store, so tehas forgets every cycle, plan, question, approval and park.
Nothing on the code host is changed. The settings, the tokens and the recorded
user ids of the accounts are not in the store and stay.

Go to v2.2.2 first, as above. Then follow
[Backups and restore](#backups-and-restore) as far as the `mv` line, and in place
of the `cp` line make a new store. `<instance>` is the name of the instance
directory and `<owner/name>` is `TEHAS_REPO`:

```
TEHAS_HOME=~/tehas ~/tehas/libexec/store init \
  --version "$(cat ~/tehas/current/VERSION)" --commit "$(cat ~/tehas/current/COMMIT)" \
  --instance <instance> --repo <owner/name>
```

`tehas state check` must say `schema      37`. Do not leave the store out: with
no `tehas.db` there, `tehas update` can get no new token and stops. Run
`tehas update --to v2.2.2` once more, which records the project's id in the new
store. Look through the open issues that carry a label of tehas before the units
start: with `TEHAS_COMMENT_APPROVAL=on` in the instance, v2.2.2 reads comments
for an approval and the new store knows of none that was used, so take
`tehas:ready` and `tehas:blocked` off an issue that must not start. Then run the last three lines of the block, and
apply `tehas:ready` again to each issue to be worked.

## The millwright

Optional. The millwright is an account that works beside the factory from
outside it: it may answer some planning questions, ask for the finish of a
stopped cycle, hold issues, and leave a parked issue to a person. It starts no
work on its own word: a program starts work for a person only through
[`tehas start`](/api#tehas-start). What runs as that account is not part of
tehas. The factory says what the account may do, and this section is that.

The millwright was called the fixer. Its old names are no longer read: a
`TEHAS_FIXER_*` setting stops every command with 78 and names the new one,
and the label `tehas:fixer-escalated` and the marker
`<!-- tehas:fixer issue=<n> action=... -->` count for nothing. The state
store's schema 16 writes `millwright` in every row that still said `fixer`
(a start, a line of history, an approval, a refused note), so `tehas history`
and `tehas export` name the millwright one way, and the MCP session tools
answer `millwright` for a run recorded under the old word. The `plan.json` of
`tehas export` lists an answer's mark as `millwright` alone. [`tehas
api`](/api#tehas-api) names it `millwright`.

- **By default, it is the bot.** The millwright is the adapter's app,
  the login in `~/tehas/state/github/login`; it is not a setting, except
  `TEHAS_BOT_LOGIN` with an upstream named: then it is the bot's login, a
  line the factory's manager writes and the load reads in place of
  `state/github/login`, and it gives the bot and the millwright
  ([adapter-upstream](/contract#adapter-upstream)). `tehas adapter
  check` prints it (`acting as <slug>[bot]`), and so does
  `tehasbot adapter-token --check`, which is the one ask that prints the
  account. github.com's REST API names an app with
  `[bot]` and its GraphQL API without, so tehas takes the two as one account,
  and no other. Because every agent posts as the bot, a `tehas:ready` from
  the bot is never a person's approval. A `tehas:ready` or
  `tehas:plan` the bot applies is never the millwright's either, whatever
  the settings say. So the bot as millwright answers questions and asks for
  finishes, but its labels never start or plan an epic's part: that needs a
  second app (below). The bot is never one of `TEHAS_ALLOWED_LABELERS`:
  loading the settings stops with 78. Before the app's login is known there
  is no millwright, and the account's labels count as any outsider's.
  `TEHAS_MILLWRIGHT_LOGIN` is not a setting: a line in `instance.env` stops
  every command with 78. The approval record names the millwright without
  `[bot]`.
- **Or a second app.** `TEHAS_MILLWRIGHT_APP=<slug>[bot]` in `instance.env`
  makes that app the millwright in place of the factory's own. The factory
  still acts as its own app, and its bot's `tehas:ready` then counts as any
  outsider's: agents post as the bot, so they cannot act as the millwright.
  The epic grant (below) works only this way. `tehas update` records the
  second app's user id beside the labellers' (see
  [Accounts by user id](/tools-update#accounts-by-user-id)).
- **Its `tehas:ready` starts nothing.** The poll takes it off and says so, as
  it does an outsider's. The one exception is a second app's label on an
  epic's part (below). 2.0 took out the grant that let it start a cycle again
  on an issue a person approved before, and the feed that let it start an
  issue a person wrote. Their settings,
  `TEHAS_MILLWRIGHT_MAX_RETRIES`, `TEHAS_MILLWRIGHT_FEED` and
  `TEHAS_MILLWRIGHT_MAX_FEEDS`, are no longer read: a line of one loads, the
  load says so once, and the line can go. Its comments marked `action=retry`
  or `action=change` went into the record of such a start; they now do
  nothing. Its `action=answer` and `action=finish` comments work as below.
- **With epics, it may start and plan an epic's parts.** Optional, off
  unless `TEHAS_MILLWRIGHT_EPICS=on`, and only with a second app as the
  millwright (`TEHAS_MILLWRIGHT_APP`). With the default settings the
  millwright is the bot, and the bot's `tehas:ready` or
  `tehas:plan` is never the millwright's: on an epic's part it starts
  nothing, and the poll takes it off and says so. An allowed labeller's
  `tehas:ready` on an epic (an issue with open sub-issues) approves its open
  sub-issues while the epic stays open, keeps open sub-issues and carries no
  `needs-human-attention`. The approval is read from the epic's own label
  events on every poll; nothing else keeps it. Give triage rights in the
  repository only to people who may also approve: an issue that anyone links to
  an approved epic may be planned on that approval, and one written before it
  may be started too, as below. On a sub-issue of such an epic, the
  millwright's `tehas:ready` starts the first cycle, and its `tehas:plan`
  starts a planning session, when an allowed account or
  tehas itself wrote the issue and last changed its title and text (tehas's
  planner writes a sub-issue's plan as tehas), nobody else changed them
  since the millwright's label, and the issue carries none of
  `tehas:improvement`, `needs-human-attention` and
  `tehas:millwright-escalated`. Otherwise the label comes off and the issue
  says why. An issue whose edit record could not be read is refused the
  same way: it is not taken as never edited.

  A start asks for more: the person's approval covers the sub-issues that
  were open when the label went on the epic, with the titles and texts they
  had. A sub-issue written after that, one whose title or text anyone changed
  after that, and one anyone opened again after that start nothing on the
  millwright's `tehas:ready`. The person's own changes count
  too, since a session may write as that account, and so does a change in the
  same second. One whose times could not be read is refused as well. So the
  millwright may plan a sub-issue of an approved epic, but the new plan waits
  for a person. The label comes off, and the log and one comment on the issue
  say why. To go on, an allowed labeller reads the issue and applies
  `tehas:ready` to it. `tehas:ready` on the epic again covers all its
  sub-issues as they stand then, and the millwright may start them. Only the
  newest application on the epic counts.

  tehas does not see when an issue became a part of the epic. An issue
  written before the approval, and open and unchanged since, counts as covered
  though it is linked to the epic after it. It may be one an agent filed as
  tehas and no person has read. So look at the epic's list of parts from time
  to time while the approval stands, and close the epic to stop its parts.

  Closing the epic takes the approval back. An epic that anyone opened again
  in the second of its approval or later approves nothing, and the millwright
  neither plans nor starts a sub-issue on it until an allowed labeller applies
  `tehas:ready` to the epic again. An opening whose time could not be read
  counts as later. An epic closed and opened again before its approval is
  approved as any other. `needs-human-attention` on the epic stops its parts
  only while it is on. Neither stops a cycle that already runs or a planning
  session that is open.

  To hold one sub-issue, take `tehas:ready` off it. That ends the epic's
  approval for this sub-issue alone: put on again by the millwright, the label
  starts nothing, and `tehas:plan` of the millwright starts
  no planning session. A removal by any account counts, in the second of the
  approval or later, except one by the factory's own account, which takes
  labels off as it works. The label comes off, and the log says why. For
  `tehas:ready` a comment on the issue says why too, each time the label comes
  off; for `tehas:plan` the comment says only that the
  account that applied it may not authorise work. An allowed labeller brings the approval back: `tehas:ready`
  on the sub-issue, or on the epic again. A label history that could not be
  read whole starts nothing. A sub-issue that `tehas start` approved on the
  host needs no label, but taking the label off holds it as well, and so does
  `tehas start N --clear`. [A hold comment](#a-hold-comment) ends the
  approval for the sub-issue as well, with the label on it or not.

  Taking `tehas:ready` off the epic ends the approval of its sub-issues, the
  ones that ran already too: a retry after an outage, a
  refresh, a planning turn that waited and the millwright's answer to a
  planning question wait for a person or are dropped, and the log names the
  epic. So whoever takes the label off an epic, if only to tidy up, also stops
  the refresh of its sub-issues' open pull requests. Closing the epic does not.
  The same accounts count as on a sub-issue. `tehas:ready` by an allowed
  labeller, on the epic or on the sub-issue, brings back a refresh, and a retry
  that no poll has dropped yet. On the epic it covers
  a sub-issue that ran as it stands then: one changed or opened again after
  that waits for the label on itself, or on the epic once more, and its retry
  is dropped. One that a poll has dropped does not come back with
  the label on the epic: the sub-issue then starts on a person's own
  `tehas:ready` on it, or on an answer to its question. A sub-issue approved by a label that a person
  put on it does not rest on the epic; one that the millwright or the factory
  labelled for its epic does. `tehas start N` starts that one sub-issue also
  while the label is off its epic: it is the act of the person at the host.
  When the label `tehas:ready` is deleted in the repository, the parts under
  such an epic wait until a person puts it on again: the epic no longer carries
  it. That holds whether or not the epic's history names who took it off. Where
  it names nobody nothing is dropped, and the log says that `tehas:ready` on
  the epic or on the sub-issue again starts it.

  Where the epic's history could not be read, or the epic that gave the
  approval is not found, the start waits, and a label on the sub-issue frees
  it.

  An epic that tehas could not read at a poll decides nothing. The millwright's
  label stays on the sub-issue, the log names the epic it waits for, and the
  next poll asks again.

  The start is recorded as the person's label on the epic, `how:
  "approved"` by that person, and the session as theirs, so the millwright
  answers its questions as in any session a person started. The other checks
  of any start still apply.
- **It may answer a planning question**, by a marked reply, only when
  no person has answered the same question: a person's reply wins,
  whichever came first. And only in a session an allowed account's
  `tehas:plan` started, fewer than `TEHAS_MILLWRIGHT_MAX_PLAN_ANSWERS` times in
  the session (3 unless the instance says otherwise), and never for two
  turns in a row, so a person sees every second question at most. Nor once
  `tehas:ready` was taken off the issue since the session was opened, by any
  account but the factory's own, or off the epic the session came from: a
  person answers then, or puts `tehas:ready` on again; while that could not be
  read, the reply waits. A session that a person's own label on the issue
  opened came from no epic. For one that the millwright's
  label opened the epic is the one the issue was a part of when the session was
  opened, also when the issue was moved since, or is a part of none by now. The
  record of a session opened before 2.3 kept that names no epic: there it is the
  one the issue is a part of when the reply is read, and where it is a part of
  none, the reply waits for a person. It may
  not end the session. Its reply starts with the line
  `<!-- tehas:millwright issue=<n> action=answer -->`, and the agent is told
  the answer is the millwright's. A comment of its account that does not
  start with that line is no reply at all, and nothing is said of it: by
  default the millwright is the bot, so the host's own notes are its
  comments too. A marked reply that breaks a rule above is ignored and the
  bot says why once.
  To overrule it, reply before the next poll, or reply to the next question. The session on the state store
  (`plan-show`) keeps who started it and who answered each turn, and
  whether the millwright did.
- **It may ask for a finish** of a stopped cycle with a marked comment and
  `tehas:finish`, on a person's approval of the text as it is, as
  [finishing a stopped cycle](#finishing-a-stopped-cycle) says.
- **`tehas:millwright-escalated`** is the millwright's word that a person decides.
  The factory does nothing on it; a start takes it off.
- **It may hold issues** with `tehas:blocked`, and name the blockers in a
  marked comment, as an allowed labeller may (see
  [What happens next](#3-what-happens-next)). That starts nothing: an
  issue still needs a `tehas:ready` that counts. When to apply it, and how
  often, is the millwright's to decide, not the factory's. No label orders
  the queue: the order ready issues start in is set on the host with
  [tehas order](/api#tehas-order), by a person or by a host program that runs
  the factory. A millwright that runs as such a program orders the queue
  that way.
- **Each cycle's end leaves a line** of history in the state store
  (`~/tehas/state/tehas.db`), the last 50 of each issue: when, its status,
  last step, cap, park reason, failure, whether a provider outage stopped
  it, whether it parked, its pull request, who started it and how. A
  planning turn leaves one of its own in the store too, with `kind` `plan`.
  `tehas history` lists both, oldest first, and `tehas export` copies what a
  cycle left behind. A millwright reads the code host, not these records.
- **A park that repeats the park before it says so.** A cycle that parks the
  way the issue's previous end parked, on the same step, cap, park reason,
  failure kind and failure cause, is one of a run of parks. Its comment carries
  the host's line above the choices, which names the place in the run, the step
  and the cap, and says that a retry on the same text will likely stop the same
  way. `tehas history` says the same of a line: `repeat` in `--json` and
  `repeat <n>` in the plain listing, on the park of a run only, and counted
  from what the store keeps of each end rather than from anything the comment
  left behind. Only the end just before a park puts it in a run: a merge, a
  handoff or any end that was not a park breaks the run, and a park of a
  provider outage is neither a repeat nor the park a run is counted from,
  because an outage has its own rule of retries. Nothing about a run changes
  what the cycle does: it parks, asks and waits as it would have.
- **The park comment carries the park's facts.** The bot's park comment,
  with boxes or without, has the line
  `<!-- tehas:park issue=<n> step=<step> kind=<failure kind> provider=<0|1> sig=<sha256> -->`.
  `step` and `kind` are the history line's, cut to `[a-z0-9-]`, and empty
  when the cycle had none. `provider` is 1 when a provider outage stopped
  it. `sig` is the sha256 of the history line's
  `step|cap|park_reason|failure_kind|failure_cause`, each field as the store
  keeps it: its characters outside the field's set, then its first bytes up to
  the field's bound (`step` 40 of `[A-Za-z0-9_.-]`, `cap` 80 of those and `:`,
  `park_reason` and `failure_kind` 40 of `[a-z-]`, `failure_cause` 60 of the
  set of `cap`). Of a lean cycle `step` is the one before it handed the issue
  back, such as `ci`, and when its own check was red the cause is
  `ci:full`, the one check that pi-rukas 3.0 and 3.2 name, so two stops on it have the
  same `sig`. Two parks with the same
  `sig` stopped the same way. The free text of a park stays out of the
  marker. Only the bot's comments count: a reader ignores the line in
  anyone else's.

## Refreshes

A pull request the factory
opened waits in `tehas:awaiting-merge` for a person. While it waits, other work
merges, and it may start to conflict with the branch. A refresh is a cycle that
merges the branch into that pull request, resolves the conflicts and pushes to
the same branch: the same pull request, its review kept. Never a rebase, a
force-push or a second pull request. It needs a sandbox image whose pi-rukas
takes `--continue-pr` and says so with `features.continuePr` in its
`--capabilities` (pi-rukas#1468, in v0.14.0); until then a refresh starts
nothing and the dispatcher says so.

**Who asks.** The factory does not look for conflicts on its own. What
schedules its refreshes (an industry, an operator, a script) asks for one pull
request at a time with `tehas refresh --pr N` (see
[tehas refresh](/tools-adapter#tehas-refresh)). It reads that pull request
now and keeps it when it is the bot's, closes exactly one open issue carrying
`tehas:awaiting-merge`, or `needs-human-attention` after a handoff that left
the pull request open, without `tehas:running`, is the only open pull request
that closes it, and comes from a branch of the repository. A draft is read as any other pull request. When the adapter says it is
`CONFLICTING` or `UNKNOWN` it writes a request,
`~/tehas/state/refresh/<issue>.json`, with `"asked": "pr"`; otherwise it exits
3 and says why. Each run writes one line to `~/tehas/logs/refresh.log`:

```
2026-10-18T09:00:00Z asked for pull request #50: wrote the request of #7
```

The dispatcher starts every request it finds as below and counts it in the
demand of `tehas status`, whoever wrote it. A request left by the timed scan
of an earlier version, without `"asked"`, is checked the same way: it starts
when its pull request still qualifies and goes when it does not.

**When it starts.** The dispatcher checks each request again at the start,
and starts it on the word of the person whose approval the pull request's cycle
rests on (the `by` of the approval of the issue's last start, or the person's
approval it rests on after the millwright):

- the issue is open, carries `tehas:awaiting-merge` or `needs-human-attention`
  and none of `tehas:millwright-escalated` and
  `tehas:plan`, and no planning session is open on it. While a cycle runs on
  it, or it carries `tehas:running`, the request waits. A handed-off
  issue that carries `tehas:ready` gets the fresh cycle a person asked for,
  not a refresh; a `tehas:question` the handoff left behind is no bar, and the
  start takes it off;
- its body is the body that person approved, and nobody outside
  `TEHAS_ALLOWED_LABELERS` renamed or edited it since;
- the pull request is still the bot's, the one open pull request that closes
  the issue, at the head the request named, and the adapter still says
  `CONFLICTING`. A person who pushed to it since is handling it. A push before
  the request is part of it: the refresh takes the branch's head as it is.
  Look at the branch's commits before you ask for one;
- fewer than `TEHAS_REFRESH_MAX_PER_PR` refreshes of it since that approval (2 unless
  the instance says otherwise), and none that parked. A start that failed
  counts as none: where the mark of a refresh could not be put on the pull
  request, or the cycle never ran, the dispatcher writes the record back as it
  found it and asks again on the next run. A refresh whose sandbox
  [cannot push](/troubleshooting#the-sandbox-cannot-push) ran nothing either:
  it writes its request again and is not counted. The count is what the bot
  itself saw start.

A request that fails a check goes, and the dispatcher's log says why. At the
cap or after a parked refresh the bot says so on the issue, once: a person
resolves the conflict, or closes the pull request and then applies
`tehas:ready`. While the pull request is open, `tehas:ready` starts nothing: it
is taken off, as for any issue whose open pull request closes it. A pull
request that carries `tehas:refreshing` waits.

A refresh starts with no act of a person, so it waits once `tehas:ready` was
taken off the issue after that approval by any account but the factory's own,
which takes the label off as it works. The request stays, takes no slot and
keeps no room, and other refreshes go on. The log says it once, and
`tehas status` for as long as it lasts: `refresh   held: the refresh of #7
waits: ...`. To let it go on, an allowed account applies `tehas:ready` to the
issue: that starts no cycle while the pull request is open, and the refresh
starts on it. On an issue that also carries `needs-human-attention`, as after
a hand-off, the label drops the request instead. To drop it otherwise, close
the pull request. A refresh whose removals could not be read waits the same
way until a poll reads them. Where the approval came from an epic, the label
taken off the epic counts as well ([the millwright](#the-millwright)).

**The refresh lane.** Refreshes run in a lane of their own, so a conflicting
pull request is refreshed while every cycle slot is busy. At most
`TEHAS_REFRESH_SLOTS` refreshes run at once (1 unless the instance says
otherwise), and they do not count against `TEHAS_MAX_CYCLES`. The slice
holds `TEHAS_SLICE_CONTAINERS` containers whatever the slots say, so new cycles leave room in it
for the lane: while the lane has a slot free, a cycle does not take the last
room of the slice. On a host with `TEHAS_MAX_CYCLES=4` and one lane
slot that is three cycles and one refresh. The poll says
`holding: tehas.slice has room for 1 more and the refresh lane keeps 1`, or
`holding: 3 of 4 free slots start: ... the refresh lane keeps 1`. With every
cycle slot busy the hold line ends `the refresh lane has 1 of 1 free`, and a
request that finds the lane full waits: `wait #<issue>: the refresh lane is
full (1 of 1)`. `tehas status` shows the lane's free slots on the slice line.
`TEHAS_REFRESH_SLOTS=0` turns the lane off: refreshes then take the cycles'
slots, and no room is kept. Otherwise the room is kept only while a request
waits or a refresh runs; the rest of the time the cycles have every slot. On
an image that cannot refresh a waiting request still keeps the room: ask for
no refreshes on such a host. Each container's CPU share and pids limit count
the lane's slots beside the cycles, so they are the same whether a refresh
runs or not.

Pause, the limit, the slots of the lane and the slice's room hold a refresh as
they hold any start; the limit of `tehas limit` counts refreshes and cycles
together. `TEHAS_MAX_AWAITING` does not: the pull request is open already,
and the start takes `tehas:awaiting-merge` off. A refresh goes after the ready issues of the
start order and before the other ready issues. A refresh that waits for room counts in the demand of
`tehas status`.

**After a handoff.** The refresh takes a handed-off pull request, draft or not:
a handoff leaves `needs-human-attention` and `tehas:question` on the issue, and
neither keeps the refresh away. The refresh of a handed-off issue is a restart,
as a person's `tehas:ready` would be: the cycle takes `needs-human-attention`
off as it starts, the refresh's start takes `tehas:question` off, and how the
refresh ends labels the issue, `tehas:awaiting-merge` or a new handoff. The
handoff comment stays on the issue, and the pull request keeps the draft state
it had.

**While it runs** the pull request carries `tehas:refreshing`: do not merge or
push to it. The dispatcher applies it before it marks the issue, and a start
whose label change fails starts nothing. `tehasbot cycle` takes it off when the
cycle ends, whatever the outcome. The dispatcher takes it off a pull request
whose issue has no cycle running, and one applied by any account but the bot.
Where it cannot read who applied it, the label stays, the log says so, and the
poll goes on.
It looks for such marks while a refresh of this host is on record, runs or
waits as a request; a host that never refreshed reads no list of them.
Both directions go through github.com's REST issues endpoint, not `gh pr edit`,
which asks github.com a GraphQL question the bot's token may not answer
(see [issue #120](https://github.com/tehas-ai/tehas/issues/120)); a 404 is
read as a label that is not there, so a mark already gone needs no retry.

**The record and the cycle.** The approval record has `how: "refresh"`, the
person's `by` and `at`, `rests_on`, `refreshes` (the count since that
approval), `refresh_of` (`pr`, `head_sha`, `base_sha`, `branch`) and one
`retry_context` entry, source `refresh`, that tehas writes itself:

> This pull request conflicts with `main`. Merge `main` into its branch,
> resolve the conflicts so the change still does what the issue asks, run the
> gate in `.pi/verify-cmd`, and push to the same branch. Do no other work.

No comment text reaches the cycle this way. The note reaches the cycle in
`comments.json`, source `refresh`. `tehas work` passes `--continue-pr` for a refresh, and refuses a refresh
with 78 on an image that does not take it. Nothing else about the container
changes. The outcome is read as any cycle's: a refresh that pushed goes back to
`tehas:awaiting-merge` with the same pull request, one that parks parks the
issue, and no refresh of it starts again on its own.

**A refresh that conflicts.** pi-rukas up to v1.0.0 cannot finish a refresh that
has a conflict to resolve. Its develop step verifies a tree it builds by putting
the worktree's commits back onto the branch's tip, and for a continued pull request those are the pull request's own commits and the merge: they
conflict there as the merge did, however the conflict was resolved, and the
cycle stops on `consolidated-verify-conflict`. On tehas-tehas from
2026-10-24 to 2026-11-07, 13 of 16 refreshes stopped on that cap and none of
the other three pushed. So on an image whose `--capabilities` does not set
`features.continuePrMergeVerify`, `tehas work` first asks git, in the fresh
workspace and before the push check, whether the pull request's head at the
request merges with `origin/main` (`git merge-tree`). When it conflicts, no
container starts: the files go to `state/cycles/<issue>.refresh-conflict`, the
command exits 78, and `tehasbot cycle` parks the issue as a stopped refresh,
reason `refresh-conflict`, with the files named:

> Tehas ran no refresh: pull request #1453 conflicts with `main` in
> `console/dispatch/src/text.rs`. ...

The park counts as a parked refresh, so none starts again on its own. A
person merges `main` into the branch and resolves the conflict there. A merge
that is clean runs the refresh as before, and so does one made by a git that
has no such read of its own - it says the usage of `merge-tree`, or that the
command is not there - with what git said in the cycle log.

Both sides are counted before git merges them. The pull request may hold what
`main` holds and 50 000 files and folders and 512 MiB on top, with no path of
more than 40 parts; past that no container starts, and the cycle log says the
number and the bound. What the merge writes has the same bound, is removed with its answer, and it
starts no merge driver of the host's git config, which the container has not either.

A read that judged nothing starts no container. It is the run this check exists
to prevent, and no note is written for a conflict nobody saw. `tehas work`
exits 78 and says in the cycle log which part of the answer was missing: the
read ran out of time, a side is too large, git could not be started, the request's record holds no
pull request, the head of the record is no commit, git wrote no tree object and
named the side it could not merge, or git wrote a tree object and answered a
status that is no answer. The same fault sits on the preflight log of the
cycle: a name that cannot be opened for the push check or for the product's
install ends the start with 78 and says the name and what the system answered,
and is not told as a sandbox that refused to push.

**What it does not do.** Failing checks and requested changes, pull requests
the bot did not open, from forks or closing several issues, and conflicts
between two open pull requests of the factory: each is resolved against the
branch when the other merges.

**No timed scan.** Earlier versions also ran `tehasbot refresh` on
`tehas-refresh.timer` and looked for conflicts every `TEHAS_REFRESH_EVERY`
minutes when `TEHAS_REFRESH_CONFLICTS=1`. That scan is gone: `install.sh`
stops and disables the timer and removes its two unit files. Neither name is
a setting any more. A line with a value they took (`0` or `1`, and 1 to 1440
minutes) still loads and does nothing, so take it out when you can; any other
value stops every command with 78. Both are rows of `api/renames-1.0.tsv`, so
`tehas update --check` lists such a line.

## Updating tehas

An update is a person's choice: nothing updates tehas on its own. Run
`tehas update --check` to see the version installed, the newest release and
the `Adopter action` of each release between, do what they ask, then run
`tehas update`. `tehas update --to <version>` goes back (see
[Rolling back tehas](/host#rolling-back-tehas)). While the instance still
sets `TEHAS_CONTROL_ISSUE`, install.sh reads that issue under the
dispatcher's hold, before the first copy of a program of the new release,
and only when the host flag and the marker of an earlier read are both
absent: if the pause mark is on it, or its last pause event left it
paused, install.sh carries the pause to `state/pause.json` with by
`tehas update` and says so; the marker makes the read a once-per-host act,
whether or not a pause was found, and `tehas resume` lifts a carried pause.
An issue that is not there, and a setting that names no issue, can hold no
mark: the read is marked and the update goes on. A read that fails stops
install.sh with 69 before any program is copied and writes the host pause
flag first, owned by the update, as its hold (fail closed), so the old
programs and the old dispatcher keep running and no new cycle starts: a
later clean read takes off only that hold, never a pause an operator asked
for, and a `tehas pause` taken over the hold writes a flag of the
operator's own. A hold written by an update from before the flag carried
an owner names nobody: it stands until `tehas resume`. Fix the network or
the token and run
`tehas update` again, or let the host skip the read by making the marker
of the carry's once by hand, an empty file at
`$TEHAS_HOME/state/pause-carried` in mode 0600, the way the carry itself
writes it. The marker skips the carry for good: before making it, look at
the old control issue for a `tehas:pause` label and run `tehas pause` first
if it has one. Run `tehas status` after updating, and `tehas
resume` after checking when the host should work. An update does not wait for
the running cycles and needs no drain: each cycle and planning turn runs from
its own copy of the code, so it ends on the version it began on, and the next
one starts on the new version (see [Updating tehas](/host#updating-tehas)).
There are two exceptions. The update from 2.1 to 2.2 is refused while a cycle
or a planning turn runs: run `tehas drain --wait 3600`, then `tehas update`,
then `tehas limit clear` (see
[The dispatcher's lock](/tools-update#installsh)). The other is the update from
0.30.x to 1.0: see
[Updating from 0.30.x to 1.0](#updating-from-030x-to-10).
This release updates a host on v1.3.0 or later: its store is at schema 23,
which v1.3.0 and later wrote. An older host installs a v1.4 release first:
the store refuses an older database, and the
record files a tehas before the state store kept are no longer imported. While
such a file is still in `state/`, every poll stops with exit 78 and logs
`ERROR: records of an older tehas at <path>; this release does not import them`:
move it out of `state/`. How it works is in
[Updating tehas](/host#updating-tehas). A host installed from a checkout keeps
pulling it until it is moved: see
[Move a checkout host to releases](/host#move-a-checkout-host-to-releases).

### Updating from 0.30.x to 1.0

1.0 renames and removes settings, labels, command forms and fields of the
`--json` objects, changes exit statuses, and migrates the state store. Every
renamed or removed public name is one row of `api/renames-1.0.tsv` in the
release. tehas does not edit `instance.env`: it is a checkout of your
settings. 1.0 updates a host on 0.30.x, 0.31.x or 0.32.x. A host on 0.31.x or
0.32.x already refuses every setting below, so its instance needs no rename.
A 0.30.x host can name only a release candidate or the release with `--to`,
not an alpha or a beta; [From v0.30.x, v0.31.x or v0.32.x](/tools-update#from-v030x-v031x-or-v032x)
has the rest and a known limit for a factory a program manages. The steps:

1. **Be on 0.30 or later.** 1.0 migrates a store that v0.30.0 or later wrote.
   A host on an older release runs `tehas update --to v0.30.6` first; 1.0
   refuses an older store with exit 78 and installs nothing.
2. **Edit the settings.** Change `instance.env` and `~/.config/tehas/env`
   from the tables below, or from the 1.0 Adopter action that
   `tehas update --check` prints. On 0.30.x, `--check` is 0.30's own check: it
   prints the release notes and the version it would switch to, and lists no
   setting.
3. **Drain.** Run `tehas drain --wait 3600` and wait for it to say no cycle
   runs. On 0.30.x it exits 1 when cycles still run at the end of the wait (3
   from 1.0 on): wait, and run it again. This update changes the store's schema
   and the settings a running cycle reads, so it asks for a drain.
4. **Update.** Run `tehas update`. It asks 1.0's settings check before it
   switches `~/tehas/current`. While a line is left to fix, it stops with 78,
   names every such line at once and switches nothing: fix them and run it
   again.
5. **Labels.** Run `tehas labels`: it makes and pins `tehas:classic` and gives
   `tehas:improvement` its new description.
6. **Start.** Run `tehas limit clear`.

**Settings renamed.** Same values, new names, in `instance.env`:

| Was | Is |
| --- | --- |
| `TEHAS_INDEXING` | `TEHAS_SITE_INDEXING` |
| `TEHAS_ANALYTICS_SRC` | `TEHAS_SITE_ANALYTICS_SRC` |
| `TEHAS_ANALYTICS_SITE` | `TEHAS_SITE_ANALYTICS_NAME` |
| `TEHAS_ANALYTICS_COOKIE` | `TEHAS_SITE_ANALYTICS_COOKIE` |
| `TEHAS_CONCURRENCY` | `TEHAS_WORKSTREAMS` |
| `TEHAS_TICKET_CONCURRENCY` | `TEHAS_MAX_CYCLES` |
| `TEHAS_REFRESH_MAX` | `TEHAS_REFRESH_MAX_PER_PR` |
| `TEHAS_OWNER` | `TEHAS_ASSIGNEE` |

The four `TEHAS_SITE_*` names of this table are ignored from 2.4: going there,
take their lines out instead of renaming them.

In `~/.config/tehas/env`, the program that manages the factory writes
`TEHAS_MANAGER_VERSION` in place of `TEHAS_INDUSTRY_VERSION`. The old name is
ignored, not refused.

**Settings removed.** Take these lines out of `instance.env`. Set to a value,
most stop every command with 78; the exceptions are noted:

- `TEHAS_IMPROVE_REPO`, `TEHAS_IMPROVE_RUKAS_REPO`, `TEHAS_IMPROVE_RUKAS_SKIP`,
  `TEHAS_IMPROVE_MAX_OPEN`: the improvement loop is removed. The update removes
  its timer. `~/tehas/tmp/improve` and `~/tehas/logs/improve.log` stay on the
  host until you remove them.
- `TEHAS_CYCLE_REPORT`: the cycle's report has one form.
- `TEHAS_EASY_MERGE`: every refresh is the full refresh cycle. A blank value and
  `0` are ignored.
- `TEHAS_CONTAINER_MEMORY`, `TEHAS_CYCLE_CPUS`, `TEHAS_CYCLE_CEILING`: the
  automatic cycle count is removed. `TEHAS_MAX_CYCLES` sets the count.
- `TEHAS_BOT_LOGIN`, `TEHAS_MILLWRIGHT_LOGIN`: the bot and the millwright are
  the login of the adapter's app, or the app `TEHAS_MILLWRIGHT_APP` names, except
  `TEHAS_BOT_LOGIN` with an upstream named: then it is the bot's login, a
  line the factory's manager writes and the load reads in place of
  `state/github/login` ([adapter-upstream](/contract#adapter-upstream)).
- `TEHAS_GITHUB_APP_INSTALLATION`: the installation is looked up from
  `TEHAS_ADAPTER_APP_ID`.
- `TEHAS_REFRESH_CONFLICTS`, `TEHAS_REFRESH_EVERY`: nothing looks for
  conflicts on its own. Have the program that runs the factory ask for a
  refresh with `tehas refresh --pr N`. A value they took before still loads and
  does nothing; any other value stops every command with 78.

**Settings that changed.**

- `TEHAS_DRIVER` keeps its name: an empty value and `lean` load, and every
  start runs the lean driver, the only driver since 2.4. A line of `classic`
  stops every command with 78: take the line out before updating.
- `TEHAS_ENERGY` in `~/.config/tehas/env` takes `on`, `off`, `1` or `0` like
  every switch. Any other word stops every command with 78.
- `TEHAS_RELEASE_REPO`: an instance that names a repository whose releases are
  signed with another key can no longer update from it. Take the line out to
  update from tehas's own releases.
- `TEHAS_CLONE_DEPTH` is new: a workspace's clone keeps that many commits, 100
  by default. Set `TEHAS_CLONE_DEPTH=0` to keep full history, as before.
- Some values are checked more strictly. If a command stops with 78 after the
  update and names `PI_ENSEMBLE_HOST_ALIASES`, `TEHAS_WORK_REPO`,
  `TEHAS_HOME`, `TEHAS_INSTANCE_DIR`, `TEHAS_UPDATE_LOCK_WAIT`, a
  `TEHAS_MODEL_KEY_<NAME>` or an MCP setting, fix that line as the message
  says. `tehas disk` and `tehas setup` refuse a value in a settings file that
  holds a `$` or a backtick outside single quotes.
- A limit file whose `cycles` is not plain digits, such as `1.0` or `01`, reads
  as `unreadable`. Step 6's `tehas limit clear` rewrites it.

**Labels.**

- `cross-project` is no longer used. It stays on the code host until you delete it.
- `tehas:improvement` stays, described as filed by the factory.
- `tehas:classic` is new; `tehas labels` makes it.
- `tehas:lean` names the lean driver, the only driver since 2.4; every start
  runs lean with or without it. `tehas:classic` is kept as an inert name and
  starts nothing: the poll says why once and an account named in
  `TEHAS_ALLOWED_LABELERS` takes it off. An issue with both labels starts
  nothing until it does.

**Command forms.** Change scripts and notes that call the old forms:

| Was | Is |
| --- | --- |
| `tehas setup --labellers "a b"` | `tehas setup --labelers "a b"` |
| `tehas setup --token-file`, `--app-installation` | Gone. Unknown options, exit 64 |
| `tehas analytics export <file>` | `tehas analytics copy --to <file>` |
| `tehas pause <reason>` | `tehas pause --reason "<reason>"` |
| `tehasbot refresh --pr N` | `tehas refresh --pr N`. The old form stays through 1.x |
| `tehasbot github-token --check` | `tehas github check` |
| `tehasbot github-writes` | `tehas github writes` |

**Fields.** A program that reads tehas's `--json` objects or the MCP tools
reads the new names. Each one is a row of kind `field`, `value` or `word` of
`api/renames-1.0.tsv`:

- `tehas status --json`: the step fields of `running[]` (`step`, `stepNumber`,
  `stepTotal`, `round`, `roundLimit`, `stepSince`) are under
  `running[].progress`. `room.slots` is gone.
- `tehas history --json` and `tehas export --json`: `runs`, not `cycles`, with
  the step of a line under `runs[].progress`. A run recorded as `fixer` says
  `millwright`. In `plan.json` of `tehas export`, `answers[].millwright`
  replaces `answers[].fixer`.
- `tehas start --json`: `approval.bodySha256` and `approval.titleSha256`.
- `tehas refresh --pr N --json`: `headSha`, not `head_sha`.
- `tehas disk --json`, `live/disk.json` and the MCP tool `factory_disk`: `time`,
  not `generatedAt`. `factory_disk` no longer has `dockerRoot`.
- The MCP tool `factory_status`: `manager`, not `industry`. Health's
  `checks.industry` is `checks.manager`. `factory_sessions` filters by `how:
  "millwright"`, not `fixer`.
- `tehas api --json`: `millwright` replaces `fixer`, and the features
  `millwright-grant`, `state-copy`, `refresh-pr` and `host-message` replace
  `fixer-grant`, `store-copy`, `refresh-pr-starts`, `refresh-pr-lane`,
  `refresh-pr-json` and `host-message-health`. 2.0 took `millwright-grant`
  out again.

**Exit statuses.** Every public command now uses one scheme, with the
exceptions [the contract](/contract#exit-statuses) names: 0 done, 1
failed, 3 the command worked and the answer is no or not yet, 64 a bad
argument, 78 settings missing or malformed or a feature that is off, 141
standard output closed. A script that reads the old numbers reads:

- 3 where it read 1 from `tehas status`, `tehas drain`, `tehas update --check`
  (something to update) and `tehas start` (no such open issue);
- 3 where it read 78 from `tehas check-product`;
- 78 where it read 69, and 1 where it read 70 or 73, from `tehas analytics`;
- 1 where it read 78 from a `tehas setup` whose product check failed.

[The contract](/contract#exit-statuses) has every command's statuses.

**The Protolab.** Files linked by a member or collaborator who is not in
`TEHAS_ALLOWED_LABELERS` leave the Protolab at the first pass after the update.
Add the person to the list, or have an allowed account link the files.

## The speed lane

The speed lane is a self-hosted GitHub Actions runner with the label
`speedlane` and not `tehas`, on a machine that runs nothing else, one job at a
time. An ordinary `verify` job asks for `[self-hosted, forge]`, the runners on
the machines with the memory and the disks for a full run, and never takes the
speed lane, so a release gate or an urgent batch does not wait behind them.

Three things run there:

- **The release gate**, `.github/workflows/release-gate.yml`. Started by hand
  (`workflow_dispatch`) with the full commit id to gate. Three of its jobs
  run on the lane, and each stands alone: it checks that the commit id is
  a full one, checks that commit out and sets up only the pinned tools it
  needs. `verify` runs `scripts/verify.sh` with `TEHAS_TEST_JOBS` and
  `TEHAS_TEST_MEMORY_MAX` set from the runner's own cores and memory; when
  it fails, the full log of every task is kept with the run as the
  artifact `verify-log-<attempt>`. `adapter` fetches the adapter's
  component with the route table and operations its
  package carries, as `api/adapter/component.pin` names, and holds them to
  the adapter's world and to the route hash the default entry names with
  `cargo xtask adapter-component`, the same comparison `pack-release.sh`
  makes through its pack, proofs or no proofs, so a cut whose pin is not of
  the world fails the gate before pack is ever asked. The same command
  holds the plugin's package to the hash of its `dist/` in
  `api/plugins-default`, as `tehas update` does on a host with plugins on,
  and `scripts/pinworld-laws.sh` runs the laws of the rig on that
  component. `image` builds the sandbox base image and the sandbox image with
  `host/sandbox/build.sh`, as a host builds them, and runs vipune, jq and
  codebase-memory-mcp in the image offline. It also holds the `gh` lines of the
  pi-rukas in that image to what `tehas-forge` serves
  ([below](#the-gh-lines-of-a-new-pi-rukas)). A red job is run again alone:
  `gh run rerun <run> --failed` runs the red jobs and the `proofs` jobs
  that waited for them, and not a job that passed, so a red `image` does
  not run `scripts/verify.sh` again. The rerun is the same run, with the
  same title, and once every job is green the run is green.
  The run's other jobs, named
  and not numbered: `build` makes the programs as `release.yml` makes them,
  on a GitHub-hosted runner, so a green run is a tree the release can
  build. `names` checks the names list on a GitHub-hosted runner, so the
  list is kept away from the machines that run pull requests' code.
  `properties` runs the property tests of the page models
  (`test/*_props_test.mjs`) at the larger number each writes beside its
  check, with `TEHAS_PROPERTY_RUNS=larger`, on a GitHub-hosted runner.
  `proofs` runs the Kani proofs beside the code (`#[cfg(kani)]` modules),
  with Kani at the version it pins, on a runner of its own,
  `[self-hosted, kani-shard-N]`, and it needs every other job of the run before it
  starts: std4 §7 runs the proofs last, so a quicker failure is reported
  first and no proof minute goes to a commit that fails anyway. It is
  two jobs, `proofs (1)` and `proofs (2)`, each on the runner of its own
  label, side by side. The heavy proofs run together
  on the first, which has the memory for it, and all others on the second.
  On the first the four largest start at once in a run of their own, and the
  rest run beside them. Each job reads how much memory is free, chooses by it
  how many proofs it checks at once, and says the number. At the end
  each job reads what its runs wrote: every proof of its share ran, once, and
  was successful.
  Each job starts only when Kani lists every proof that the sources name, and
  no other. `.tehas/kani-proofs.txt` has the name of each, and a test of
  `scripts/verify.sh` fails for a proof that is deleted, renamed or added
  without its line there. Nothing measures a new proof by itself: one that takes more than
  6 GiB gets a row with its memory in `MEASURED` in `console/xtask/src/kani.rs`,
  and the tests beside it fail until the proof is on the first runner, and when
  the largest proofs that may run together do not fit a runner.
  The proofs run only here, not in
  `scripts/verify.sh` or on pull requests; the property tests run their
  pull request number of 100 cases there, and their larger number only in
  this run. With no runner of its label online a job waits, and the run is not
  green until both have run. The run's title is
  `release-gate <commit> with proofs and property tests`. An alpha or a
  beta skips the proofs and the property tests: `tag-release` starts its
  run with `proofs=false`, titled `release-gate <commit> without proofs`,
  and such a run gates only an alpha or a beta. A release candidate or a
  release needs a run with both.
- **The plugin laws**, `.github/workflows/plugin-laws.yml`. Started by hand
  (`workflow_dispatch`) with an adapter plugin's tag, the sum of its package
  and the plugin commit it is cut from, it checks out the plugin's source at
  that commit, fetches the package from the plugin's release, checks its sum
  and runs `scripts/plugin-laws.sh`: the laws of `host::plugin_laws_tests` on
  the package's component, answered from the source's recordings. The run
  requires the laws, so a missing component or recordings, a law that
  skips, or a run in which no law that needs the component passed fails it.
  The script sets `TEHAS_PLUGIN_ADAPTER_WASM` and
  `TEHAS_PLUGIN_ADAPTER_RECORDED`, so it needs a head whose laws read those
  names. A plugin's candidate or final is tagged only on a green run on the
  commit and package it will release. The run lends no token and writes
  nothing.
- **Express batches.** `verify.yml` runs a pull request whose head branch
  starts with `choo-choore-` or `epic-express-` on `[self-hosted, speedlane]`,
  with its full gate. Every other pull request into main or a `release/`
  branch runs on `[self-hosted, forge]` with only the checks the change can
  affect, and every push to them runs the full gate where it always has,
  except the squash of a batch whose own pull request passed the full gate on
  the same tree: the `seen` job of `verify.yml` (`scripts/seen-tree.sh`) shows
  that run and the push runs the gate no second time. A pull request onto
  another branch runs no gate.

### How a release is gated and tagged

`scripts/tag-release.sh` gates the head of the default branch before it tags
it. It looks for a green `release-gate` run whose title names that exact
commit; a run on another commit does not count. The run must have been
started from the branch being tagged, `main` for a release candidate or a
final, its minor's branch for a patch that is tagged there, and the `release-gate.yml` it ran must be the
same file as the commit's: a run with another copy of the workflow does not
count. When the branch gets another copy between the look and the start,
`tag-release` says so and ends: run it again, and it tags the branch as it is
by then. With
one, it runs no gate of its own. With none, or only red ones, it starts one
(`gh workflow run release-gate.yml --ref main -f commit=<sha>`) and waits for
it; a run already going is waited for. It looks every `TEHAS_GATE_POLL`
seconds (30) for up to `--gate-wait` minutes (90). A run it waited for that
fails, or no green run in time, tags nothing and exits 1. The proofs run last
in the run, so a release that needs them wants a longer bound: 390 covers the
gate's 90 minutes, the proofs' 240 and an hour of waiting for a runner. A red run
whose failed jobs were run
again (`gh run rerun <run> --failed`) and passed is green, and the next
`tag-release` takes it; while the rerun goes, `tag-release` waits for it
and starts none. `tag-release` still
pushes the tag itself, so `release.yml` starts as before.

The release workflow asks for that run once more before it builds, in its job
`gate`: with the proofs for a release candidate and a final, with or without
them for an alpha and a beta, started on a branch the tag may stand on, and
with the `release-gate.yml` of the tagged commit. It
takes every run that `tag-release` takes. The job asks GitHub for the list of the
runs without a filter, and each run that fits for its own state, for a filtered
list can lag behind by many minutes. It looks five times. When it says that a run
has not ended, wait until that one is green and run the job again. When it says
that the answer is not known, run the job again.
When it says that the commit a run was started on is gone, start a new run of
the gate on the tagged commit.
When it names two versions of `release-gate.yml`, start the gate again from a
branch that holds the file of the commit; with no such branch left, tag the head
of the branch as the next version.
The job compares that one file. It does not see three things, and the person who
approves the release looks at them: a tagged commit that itself changes
`release-gate.yml`; what an earlier job left on a runner of the project's own,
which keeps its account and its folders from run to run; and a secret
`GENERIC_NAMES` that is empty, with which the gate's job `names` is green and
says that no names were checked.
A run of the gate that is stuck holds back a new one for the same commit: cancel
the stuck one first. A green run names on its page the laws its runner could not
run, each with its reason.

There is no way around the lane. With no `speedlane` runner online there is no
release of any kind, also no alpha, until one is back. `--local-gate` and
`TEHAS_GATE_RUN` end `tag-release` without a tag. `--no-verify` is refused for a
release candidate and a final; for an alpha or a beta it only skips the check
before a pull request, and no tag is made with it. std4 §7 tags a release
candidate or a final only on a release gate run in which every Kani proof
passed. The gate before a pull request `tag-release` opens (polyfills, changelog
fragments, pins) still runs where `tag-release` runs.

### The gh lines of a new pi-rukas

In a cycle's container `gh` is `tehas-forge`, which refuses a line that is not in
`api/forge/subset.toml`. The gate's job `image` reads the pi-rukas it built the
image on and names each `gh` line that is not in the table, with its file and
line. For a release candidate and a final such a line fails the job; for an alpha
and a beta it is in the log alone, so read the log of that step after a beta. The
same command by hand, on any commit of a pi-rukas clone:

```
cargo build --manifest-path console/Cargo.toml -p tehas-forge
cargo run --manifest-path console/Cargo.toml -p tehas-xtask -- gh-lines --root . \
  --source <pi-rukas clone> --commit <full commit id> \
  --face console/target/debug/tehas-forge --unknown stop
```

For a line it names, do one of three things in a pull request:

- a container runs it: serve it in `tehas-forge` and add its row to the table;
- a container runs it and can do without the answer: add its row as one that is
  refused, with phase 4;
- no container runs it, as with a line that is told to a person: add it to
  `LEFT_OUT` in `console/xtask/src/gh_lines.rs`, with why.

The log also names the rows that no place has any more, which stop nothing, and
what is read in part or not at all. Look there at a release of pi-rukas that
changes much: a flag that a line gets from another function, and a line that is
taught in one of its Markdown files, are not compared. A call whose program is no
literal `gh` is neither compared nor named. When the source is not
there, a file cannot be read or no line is found, the step fails for a beta too
and says that nothing was measured.

### Registering a speedlane runner

On the lane's machine, as an account that is not a tehas host's account (the
image build moves that account's `tehas/pi-rukas` tags), with the tools
`verify.yml`'s runner has (cargo at the `RUST_VERSION` of `host/versions.env`,
bash, git, curl) and Docker:

1. In the organization's settings, Actions, Runners, New self-hosted runner,
   take the registration token.
2. Run the runner's `./config.sh --url https://github.com/<org> --token <token>
   --labels speedlane`. The runner carries `self-hosted`, its OS and
   architecture, and `speedlane`, and not `tehas`.
3. Run one runner on the machine, so it takes one job at a time, and start it
   as a service (`./svc.sh install && ./svc.sh start`).

The lane keeps its cargo build in `~/.cache/tehas-target/<runner name>` and
its pi-rukas clone in `~/.cache/tehas-speedlane/repos/pi-rukas` between runs.

### Registering a kani runner

The release gate has two proofs jobs. They ask for `[self-hosted,
kani-shard-1]` and `[self-hosted, kani-shard-2]`, so register one runner for
each, on a machine of its own. The heavy proofs run together on shard 1,
which has the memory for it. With 180 GiB or more free, six proofs run beside
the four largest; with 160 GiB or more, four; with less, all are checked in
one run, six or four at once, which takes longest, and 100 GiB is the least. Shard 2
needs less: with 70 GiB or more free it checks eight at once, with less six or
four, and 30 GiB is the least. Each needs 8 or more cores, network access to
github.com and the Rust toolchain servers, and an account of its own that
holds nothing else: no tehas settings, no SSH keys, no gh login. The job
runs the gated commit's code as that account.

1. Make the account and give it rustup and cargo at the `RUST_VERSION` of
   `host/versions.env`.
2. Take a registration token: the organization's or the repository's
   settings, Actions, Runners, New self-hosted runner, or
   `gh api -X POST repos/<org>/<repo>/actions/runners/registration-token`.
3. As the account, unpack the runner and run `./config.sh --url
   https://github.com/<org>/<repo> --token <token> --labels kani-shard-1`,
   or `kani-shard-2` on the second. It carries `self-hosted` and its shard's
   label, and not `tehas` or `speedlane`, so no other job takes it. Write the
   account's cargo directory first in the
   runner's `.path` file, since a service does not read a login shell.
4. Run one runner on the machine and start it as a service
   (`sudo ./svc.sh install <account> && sudo ./svc.sh start`).

The first run installs Kani at the job's `KANI_VERSION` into the account's
`~/.cargo/bin` and `~/.kani`, from a bundle checked against
`KANI_BUNDLE_SHA256`; later runs reuse it until the pin moves.

## Run one issue by hand

Skips the queue, the labels and the comments:

```
tehas work 123            # exit 0 merged; 10, 11, 20, 21, 30 or 40 are the runner's own:
                          # handoff, handoff for clarification, aborted, interrupted,
                          # a crash or its time limit, refused to start. 2 means this
                          # command stopped it as stalled or at the limit, or the runner
                          # ended without a result
                          # (see tehas work: console/cycle/src/work.rs)
tehas work 123 --restart
```

It does not take the dispatcher's lock, so a poll can start a queue cycle while
yours runs. Pause the factory first, or check that nothing is ready. It does
take the issue's own lock: for an issue whose cycle is running it refuses with
exit 5 and touches nothing, and while yours runs the dispatcher starts no cycle
for that issue.

## Watching a running cycle

A cycle cannot be attached to or made interactive. It is pi-rukas run headless:
its one-shot runner, `pi-rukas-headless work-lean <issue>`, with no terminal and no
Pi session of its own: it starts a Pi process for each agent. There is no prompt to type at and nothing waits for an
answer.

What you can do is watch it, on the [plain dashboard](/dashboard) or on the host:

```
tail -f ~/tehas/live/console-123.txt     # the console the dashboard shows
tehas console 123                        # its last lines, masked
tail -f ~/tehas/logs/work-123-*.jsonl    # the runner's NDJSON progress
docker exec -it tehas-work-123 bash      # a shell in the cycle's container
```

The shell is beside the session, not in it, and it is in the workspace the
agents are working in: what you change there changes the cycle. Do not use
`docker attach`. It shows the runner's output, not a Pi interface, and an
interrupt typed there reaches the runner and ends the cycle as interrupted.

To steer a cycle, let it park or stop it, make the issue clearer and apply
`tehas:ready` again. To work with pi-rukas interactively, start a session of
your own, as below.

## Work by hand on the host

The host that runs the factory is also a place to work yourself. Log in with
your own account and start a session:

```
ssh alice@tehas-tehas
tehas dev              # a session in your clone, under your name
tehas dev -- -r        # resume an earlier session
```

That is an interactive Pi with pi-rukas, in the sandbox, on the factory's
models. There is nothing to configure in your account: the image, the models,
the limits and the bot's token are the factory's own, and your name comes from
your own git configuration. An administrator lets an account in once, with
`sudo ./bootstrap.sh dev`; see [Bootstrap a host](/bootstrap).

- **Where you work.** A clone named after your login, made the first time
  from the product checkout, at the tip it last fetched. It is yours and it
  stays: tehas never resets or removes it. Pull inside the session if it is
  behind. It is in the tehas user's home, `~/tehas/dev/alice` there, so you
  reach it through a session and not from your own shell.
- **Whose name is on the commits.** `user.name` and `user.email` of your own
  account, read from your git configuration every time you start. Every
  commit of the session carries them, yours and the agents'. Nothing else of
  your configuration is used: no aliases, no signing key, no credentials.
- **Who runs it.** The session runs as the tehas user, through `sudo`. You get
  the session and nothing else of that account: no shell, no Docker, none of
  the other `tehas` commands.
- **Who pushes.** The bot. The push and the pull request go through its token,
  so the code host shows the bot as the author of the pull request and your name on
  the commits. The author is a label, not a proof: it is whatever your git
  configuration says. A rule that needs a review from somebody other than the pull
  request's author looks at the bot, so read the commit authors before you
  approve.
- **The factory beside you.** Nothing is paused. A session and a cycle share
  the model endpoint, and the command tells you when a cycle is running. Pause
  the factory first if you want the models to yourself. The dashboard
  does not show a session.
- **Outside the queue.** No labels and no bot comments. The dispatcher does
  not know the session exists.

One session per clone at a time. What the session's container is given is on
[The host](/host).

Logged in as the tehas user itself, the same command takes a name for the
clone and an author, because that account is shared and has no name of its
own to offer:

```
tehas dev alice --author "Alice Example <alice@example.com>"   # the first time
tehas dev alice                                                # from then on
```

Without an author the commits carry the bot's name, and the command says so
when it starts.
