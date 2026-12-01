### Changes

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
