### Changes

- A GitHub rate limit that answers tehas's own curl calls with a 403 now
  reads as a spent budget, not as a missing permission. This covers
  `tehas setup`, `tehasbot github-token` and `console pins`. A 403 whose rate
  headers say the budget is spent, or that names a time to wait, now says
  `the budget is spent until later`. A 403 with budget left still says
  `this actor may not do this`.
- On a read-only instance, a directory of start records that cannot be read
  now ends the poll before it does anything. Before, it read as no records,
  so the same issue could start again on every poll. A directory that is not
  there still means no start is on record.
- When `state/account-ids` cannot be read, the dispatcher no longer knows its
  own questions by the bot's login. No answer counts on that poll: the
  questions are skipped, a parked issue whose Retry would be read is held,
  and the log says the bot's user id cannot be read. A file that is not
  there still leaves the bot known by its login, as before the first record.
- `tehas-cycle finish` now exits 78, not 1, when `TEHAS_ALLOWED_LABELERS`
  names no account. `TEHAS_MILLWRIGHT_LOGIN` alone does not count. The line
  on standard error is the same, and it comes before any call to GitHub.
  The command also reads the recorded user ids from the `--home` it is given,
  not from `TEHAS_HOME`. Before, with no `TEHAS_HOME`, it could miss an
  allowed person's open pull request.

### Adopter action

- A script that runs `tehas-cycle finish` and reads its exit code: treat 78
  as a missing setting. Set `TEHAS_ALLOWED_LABELERS` to at least one account.
