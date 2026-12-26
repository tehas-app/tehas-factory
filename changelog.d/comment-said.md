### Changes

- With `TEHAS_COMMENT_APPROVAL=on`, the reply to an approval comment that approves nothing, one edited, used already or written by an account that may not approve, comes at the first poll that reads the comment, with or without room for a cycle: at a limit of 0, with no free slot, and while pull requests await a merge or the memory or the disk is short. Such a comment still starts nothing and is not counted in `demand.waiting`. The reply is said once, and a paused or drained factory says none.
