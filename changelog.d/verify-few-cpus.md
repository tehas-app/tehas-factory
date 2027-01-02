### Changes

- `scripts/verify.sh` runs the shell tests after the workspace's tests, not beside them, when fewer than 4 processors are usable, counting a container's CPU quota. On a small host the two no longer compete for the same processors.
