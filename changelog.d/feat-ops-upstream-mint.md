### Changes

- With `TEHAS_ADAPTER_UPSTREAM` naming an upstream, `tehasbot
  github-token --cycle` and `--session` mint their token through the
  adapter host's mint port: the host asks the upstream, and the GitHub
  App is asked nothing on that path. The asks the App mints alone (the
  host's own token, `--access`, `--release`, `--login` and `--check`)
  refuse with a named reason, and a refused mint is not asked again
  inside its minute. Without the setting everything works as before.
  (#4421)
