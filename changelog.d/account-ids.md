### Changes

- When a reply, a park's choice, a `tehas:blocked` comment, a finish's reason or a comment for a retry does not count for the login it names, the dispatcher's log says so with the reason and what to do: no user id on record, a comment without a user id, another id than the recorded one, or an editor that could not be read. While the issue waits for a reply, a choice or a `tehas:blocked` comment, `tehas status` shows it on the issue's line, and `status --json` has `held` with `why` `account`. "Accounts by user id" on the manual's update page has a table of these.
- While the newest reply of a listed login has no user id, none is recorded for the login, or its editor is not known, no older reply acts and the issue waits.
- A retry leaves out a comment whose editor GitHub does not name, and the log names each comment it takes whose time of edit is not that of its writing, with its link.
- A first install behind an upstream asks for the accounts' user ids again at its end, and says when none is recorded yet.

### Adopter action

Look at `tehas status` after the update. Where an issue's line says that a comment does not count, do what the line says. Find out who has a login now before you run `tehas update --accept-id`. Take a person off `TEHAS_ALLOWED_LABELERS` when they leave or rename their account.
