### Changes

- A comment on an issue approves no start. The setting `TEHAS_COMMENT_APPROVAL` stays valid until 3.0, with any value; it does nothing then, and each load of the settings, so each command, says so once. A start is approved by `tehas:ready` from an account of `TEHAS_ALLOWED_LABELERS`, or by `tehas start <issue>` on the host. Where the setting was on, an issue that waited for a start on a comment does not start after the update: tehas says once on it that it wants `tehas:ready`. A cycle that runs goes on to its end; what would begin again on such an approval without a person, a retry after an outage, a refresh or a finish, does not begin, and tehas says so once on the issue. A finish that tehas or the millwright would begin on such an approval waits for a person: write the comment with your reason that a finish asks for, and within ten minutes put `tehas:finish` on the issue from the same account, as the manual says under "Finishing a stopped cycle". `tehas:plan` and its "Update this issue" are as they were.

### Adopter action

If you set `TEHAS_COMMENT_APPROVAL`, take the line out once an update to this release has finished: the update reads it, to know which issues to tell. Put `tehas:ready` on each issue that tehas names; take it off first where it is on already. Before you go back, take the line of `TEHAS_COMMENT_APPROVAL` out.
