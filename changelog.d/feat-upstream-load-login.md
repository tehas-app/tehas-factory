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
- `tehas setup` on the upstream path drops every credential source of the
  person's from the run (gh tokens, host and config directory, the askpass
  programs, git's environment-level helpers and config, git's file config
  and the ssh agent, with no prompt left open) and gives its gh and git
  only the factory's shim, so both fail closed without the token minted
  through the upstream; a run that finds no shim installed stops, naming
  the missing file. git answers no 401 with the person's netrc login (the
  run names the empty `/dev/null` as the netrc and a HOME of the run's
  own), and gh gets an empty config directory
  of the run's own under `state/gh-config`. Neither the run nor the
  first install of `install.sh` makes labels there, and each says the skip:
  with an upstream named this release leaves the labels out, and industry
  create and upgrade make them. An upstream
  run that finds an App configured before sweeps that App's cached token,
  expiry and installation from the app, access, release, cycle and session
  places, and keeps every login file.
- `console ids record` with an upstream named ends with its own status
  75 when no token could be minted through it: the same command may
  pass once the mint host answers. The first install of `install.sh`
  goes on for that status alone and says so: the ids of the accounts
  come with the first update, which records them, and until then no
  label, tick, answer or comment counts from any account. Every other
  failure of the record still stops the install with 78, and so does a
  refused mint on an installed factory, whose mint host should answer.
  With no upstream, or `direct`, a login that does not resolve still
  stops the install with 78.
- With an upstream named and no adapter host answering yet, `tehas setup`
  says so in one line and goes on: the project pin and the ids of the
  accounts wait for the first `tehas update`. On the upstream path the
  update records the project pin first, asking GitHub for it only when
  none is on record, and then the ids, one mint serving both, so a pin
  that cannot be read stops it before any id is written. An update that
  gets no token minted moves nothing and stops with 78 in a line naming
  the mint: no adapter host answers (bring the adapter host up, or drop
  the upstream setting), or the mint was refused (fix what the refusal
  names, then run the update again). `bootstrap.sh plugins` writes,
  beside the credential file, `~/.config/tehas/adapter-sock.env` holding
  the adapter host's socket directory (one file per login user), and the
  host's `env.sh` exports it, so a person's commands mint through that
  socket too. `tehas setup` sets `TEHAS_FIRST_INSTALL` for both of its
  `install.sh` runs: a record that could not mint through the upstream
  goes on as on a first install.
- With an upstream named, the one network ask `install.sh` makes for the
  default branch runs with `HOME` at the run's own directory and a clean
  environment: no netrc, gitconfig, askpass program or ssh agent of the
  person's reaches it, on every path that runs `install.sh`, `tehas
  update` included. When that home does not stand yet the ask is skipped
  with a `WARN` to set `TEHAS_BRANCH`. `tehas setup --upstream direct`
  takes the three upstream companion lines out of `instance.env` and
  says each one as it goes.

### Adopter action

To run on the upstream path, name the upstream and its three companions
in `instance.env` (or give them to `tehas setup`), and have the
factory's manager write the bot's login as a `TEHAS_BOT_LOGIN` line in
instance.env, of the form `<slug>[bot]`. Without that line, a
`state/github/login` of that same form answers, and every load says on
stderr that the factory acts as that login until the line is written; a
file login of another shape gives the factory no bot. A host whose
adapter drop ins were written before this release: run `sudo
bootstrap.sh plugins` again, so the person's commands find the adapter
host's socket.
