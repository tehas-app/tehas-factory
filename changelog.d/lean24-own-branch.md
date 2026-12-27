### Changes

- The rules that know an issue's pull request by its branch know the branch of a
  lean cycle, `lean/issue-<n>`, too. A running cycle whose pull request is merged
  or closed is stopped by the next poll, `tehas finish` finds the work of a
  stopped cycle, and a retry with the comments leaves out what was said on the
  pull request of another issue.
