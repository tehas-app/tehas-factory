### Changes

- A checkout follows pi-rukas's 3.2 line (`PI_RUKAS_FOLLOW=release:3.2`): it gets every new pi-rukas 3.2.Z at its next `tehas update`, and a 3.3 or a 4.0 waits for a tehas change. A release pins the 3.2.Z its gate built on, as before.
- A cycle and the sandbox build take a pi-rukas whose exit codes are of version 3, as those of 3.1 on are. Version 3 adds a code for pi-rukas's verbs `merge-check` and `merge-audit`, which no cycle runs; before, tehas refused such an image with `exit codes version 3, not 2`.
- What a lean cycle does differently on pi-rukas 3.2: after the change is written and its gate has run, two reviewers read the whole change against the ticket, and at most one more session fixes what they found, after which the gate and both reviews run again. A finding they leave, or a review that did not finish, withholds the certificate, so the pull request stays a draft and the hand-back names it. A proven serious finding withholds the certificate also where the same check is red on the base branch. The person's original request, where the ticket holds one, is shown to the sessions as background: the criteria and the ticket text win over it.
- Before a cycle merges, pi-rukas 3.2 asks for an open `merge-paused` ticket and does not merge while one is open, or while it cannot ask. The `gh` of a cycle answers it: `issue list` takes `--label`, which narrows the list before the limit, and a question it cannot answer ends with an error, never with an empty list.
- The time limits stay as they were: the cycle's deadline, `TEHAS_CHILD_TIMEOUT` for each session and `verify.tierMinutes` of `.pi/work.json` for each check. The new reviewers share what is left before the deadline.

### Adopter action

- None for most hosts: the next `tehas update` builds the sandbox image on pi-rukas 3.2. It worked when the health file names a pi-rukas 3.2 release under `checks.harness`.
- To pause the merges of a product's cycles, open a ticket in its repository with the label `merge-paused`, in small letters; close it, or take the label off, and they merge again. The manual says so where it speaks of `autoMerge`.
- An instance whose `instance.env` sets `PI_RUKAS_FOLLOW=release:3.0` stays on 3.0; take the line out to follow 3.2. `release:3`, `release:3.0`, `release:3.2`, `branch:` and `commit:` are all taken.
- A project whose `.pi/work.json` sets `lean.direct` to `"attempts"` gets no certificate on pi-rukas 3.2 (trail-openers/pi-rukas#3236): such a run has no review, so each of its pull requests stays a draft and is never merged. To have them reviewed and merged, take the key out of `.pi/work.json`. `PI_RUKAS_FOLLOW=release:3.0` does not help: on 3.0 a run of that mode is not merged either.
