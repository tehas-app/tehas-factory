### Changes

- An issue that waits for an open ticket in a repository this factory cannot see
  is no longer started, and `tehas:ready` is taken off an epic whose open
  sub-issues are all of that kind; 2.2 started both (a known issue of v2.2.3).
  To go on, somebody closes the other ticket or takes the link away.
- An issue that waits for an open ticket that this factory cannot see says so in
  the log and on its `held` line in `tehas status`: "it waits for a ticket that
  this factory cannot see; somebody who can see it closes it or takes the link
  away". With more than one, both say how many. The `held` line is there in a
  poll with no room for a cycle too. When every issue in line is held and no
  cycle runs, the factory line is a `warn`, and this hold counts there.
- An epic with an open sub-issue of that kind says it too, in the log and on its
  `held` line. The comment that takes its label off says it without a number,
  and that the label can be applied again afterwards.
- The adapter tells that there is such a ticket and not which, so no line, link
  or title names one.
- `held` in `tehas status --json` has the word `unseen-ticket` for it.
- `gh issue view` in a cycle's container says how many blockers and sub-issues
  cannot be seen from there.

### Adopter action

- Where an issue does not start any more and its `held` line in `tehas status`
  says that it waits for a ticket this factory cannot see: have somebody who can
  see that ticket close it, or take the link away. Then apply `tehas:ready`
  again if tehas took it off.
