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

### Adopter action

To run on the upstream path, name the upstream and its three companions
in `instance.env` (or give them to `tehas setup`), and have the
factory's manager write the bot's login as a `TEHAS_BOT_LOGIN` line in
instance.env, of the form `<slug>[bot]`. Without that line
`state/github/login` answers as before.
