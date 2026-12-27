### Changes

- Right before a cycle merges its own pull request, the host reads whether a
  hold stands on the issue, on its epic or on the pull request: a label or a
  comment that would refuse a start. Where one does, or where that cannot be
  read, the pull request stays open for a person, the cycle ends as one whose
  pull request waits for a merge, and `gh pr merge` says why.
- A cycle merges only through `tehas-forge`. Where its container has another
  `gh`, its pull request waits for a person's merge, and the start says so.
