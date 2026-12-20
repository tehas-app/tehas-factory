### Changes

- An issue that the poll cannot read counts toward `TEHAS_MAX_AWAITING` only when the host knows a cycle or a pull request of it. Until now every unread issue counted, and a few of them could hold back all new cycles.
- The poll's log says when it ends a planning session because a person took `tehas:question` off by hand, and names the issue.
- The poll's log says what failed under its read of the open issues when the read itself gave an answer, each kind of failure once a poll.
- The draft pull request of a stopped cycle, and the comment about it on the issue, say that the branch, rebased onto the default branch, has not been through the cycle's gate, so nothing in the draft is vouched for by it. They said that its gate did not pass, which reads as a failed test and is not true where the gate passed and the cycle stopped after it.
