### Changes

- With an upstream named the load needs no `TEHAS_GITHUB_APP_ID`: the
  factory's tokens come through the adapter host. A `TEHAS_BOT_LOGIN`
  line of instance.env is then read, not refused: its value must be
  `<slug>[bot]`, and it gives the bot's and the millwright's login in
  place of `state/github/login`. A malformed value stops every command
  with 78, naming the setting and never echoing the value. `tehas setup`
  with the four upstream options skips the GitHub App step: it asks no
  App question and makes no App. `tehas api --json` lists
  `adapter-upstream-login` last in `features`.
- With an upstream named and no `TEHAS_BOT_LOGIN` line,
  `state/github/login` answers only when it holds a login of the form
  `<slug>[bot]`. Every load then says on stderr that the factory acts as
  that App era login until its manager writes the line, and a file login
  of another shape gives the factory no bot, which the load says once
  too, naming the setting and the file and never the value.
- `tehas setup` on the upstream path keeps the person's gh token off the
  run and gives its gh and git the factory's shim, so both fail closed
  without the token minted through the upstream. It makes no labels and
  says the skip: the labels need issues write, wider than the cycle's
  table.

### Adopter action

To run on the upstream path, name the upstream and its three companions
in `instance.env` (or give them to `tehas setup`), and have the
factory's manager write the bot's login as a `TEHAS_BOT_LOGIN` line in
instance.env, of the form `<slug>[bot]`. Without that line, a
`state/github/login` of that same form answers, and every load says on
stderr that the factory acts as that login until the line is written; a
file login of another shape gives the factory no bot.
