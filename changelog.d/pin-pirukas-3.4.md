### Changes

- A checkout follows pi-rukas's 3.4 line (`PI_RUKAS_FOLLOW=release:3.4`): it gets every new pi-rukas 3.4.Z at its next `tehas update`, and a 3.5 or a 4.0 waits for a tehas change. Earlier versions of 2.4 followed the 3.0 line.
- A cycle and the sandbox build take a pi-rukas whose exit codes are of version 3, as those of 3.1 on are. Version 3 adds a code for pi-rukas's verbs `merge-check` and `merge-audit`, which no cycle runs; before, tehas refused such an image with `exit codes version 3, not 2`.
- Lean keeps the test files that a run writes, in a tests folder too. Before pi-rukas 3.3 it took them back. So tehas no longer warns of a `pi-spec v1` block that asks for a test there, and the planner's brief lets a criterion ask for one. A run that takes out an existing test, or leaves fewer checks in it, can end as a draft for a person.
- Lean reviews and repairs more. After the change is written and its gate has run, two reviewers read the whole change against the issue, one of them in six passes, and at most one session fixes what they found. Where the review that follows proves a serious fault, or the gate is red, the run goes back to repair it, at most twice; before, it ended there.
- A pull request can be ready with a serious finding that no check proved, and with a proven one of grade HIGH that the old code has too, where lean had no repair left. They are listed in the pull request or in a comment on it. A proven finding of grade CRITICAL, and a proven serious fault that the change itself brings, hold it back. Before, an unproven serious finding left the pull request a draft.
- Lean runs `.pi/worktree-setup` also in a checkout of the base commit, when it has to know whether a gate that is red was red before the change. A script that fails there, or takes longer than 10 minutes, ends the run, and the cycle hands back.
- A planning session whose issue has only a word for a kind of work as its title, such as `Bug`, asks for a title that names the change, and for a new session.
- A planning turn sets `PI_ENSEMBLE_PLAN_BASE_PROBE=0`, whatever `instance.env` says: a draft that could not read the default branch gives git's first line of error as the reason, as with pi-rukas 3.0, without the folder and the git command that 3.4 would add.
- Before a cycle merges, pi-rukas asks for an open issue with the label `merge-paused` and does not merge while one is open, or while it cannot ask. The `gh` of a cycle answers it: `issue list` takes `--label`, which narrows the list before the limit, and a question it cannot answer ends with an error, never with an empty list.
- The time limits stay as they were: the cycle's deadline, `TEHAS_CHILD_TIMEOUT` for each session and `verify.tierMinutes` of `.pi/work.json` for each check.

### Adopter action

- None for most hosts: the next `tehas update` builds the sandbox image on pi-rukas 3.4. It worked when the health file names a pi-rukas 3.4 release under `checks.harness`.
- Expect longer cycles and more use of the model: up to seven sessions of one cycle ask it at once, and each repair runs the project's whole gate again. Where the gate takes long, look whether cycles now end at `TEHAS_WORK_TIMEOUT`.
- Merging by itself is off unless you switch it on. Read the list of findings in each pull request before you merge, also in one that is marked ready.
- Look whether `.pi/worktree-setup` of each product also works in a checkout of an older commit of it.
- Look whether `instance.env` sets `PI_RUKAS_FOLLOW`. With `release:3.0` the instance stays on pi-rukas 3.0, while the manual speaks of 3.4: lean takes back the test files that a run writes, and tehas no longer warns of an issue that asks for one. `tehas update` says so at its end. Take the line out, or set `release:3.4`, and run `tehas update` again. An instance that names a `commit:` or a `branch:` stays where that is, and the update says nothing of it.
- To pause the merges of a product's cycles, open an issue in its repository with the label `merge-paused`, in small letters; close it, or take the label off, and they merge again.
- A project whose `.pi/work.json` sets `lean.direct` to `"attempts"` gets no certificate (trail-openers/pi-rukas#3236): each of its pull requests stays a draft and is never merged. To have them reviewed and merged, take the key out of `.pi/work.json`.
