### Changes

- A label change whose answer was lost is no longer taken for done because the
  label is there: somebody else may have put it on, and the lost change may still
  land. What would undo it waits until the adapter's settle time is over.
- Of two writes that would undo each other, decided at the same moment, one is
  sent and the other waits. A write that was recorded and never sent holds
  nothing back for long: the first poll after 60 seconds closes it.
- A cycle whose end the state store cannot record changes no label and no text of
  its issue any more; it still posts its comments. The next poll that the store
  serves puts the labels right.
- A park takes `tehas:running` off last. When `tehas:question` has to wait, the
  question stays valid and the next poll puts the label on.
- An issue whose pull request was closed unmerged gets `needs-human-attention`,
  and not `tehas:awaiting-merge`, when the poll has to finish the label change.
- A poll does not mark an issue, or start a cycle for it, while an earlier cycle
  of it still holds its lock.
- `tehas status` says in its first line when the state store is damaged or cannot
  be read, and how to mend it. Its exit code is then 3.
