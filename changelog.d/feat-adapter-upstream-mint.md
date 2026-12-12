### Changes

- The adapter host has gained the ability to answer a cycle's mint through an upstream: where the instance names one, the host can ask the upstream's mint route through the same client the stamped calls use, and hands back the token and its expiry only after checking the answer key by key. Nothing asks the host for that mint yet: every cycle still mints its code-host token through the GitHub App until a later change takes that step. The minted token never enters a line the host writes.
