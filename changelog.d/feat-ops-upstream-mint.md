### Changes

- With `TEHAS_ADAPTER_UPSTREAM` naming an upstream, `tehasbot
  github-token` with no flag is answered with the cycle's mint through
  the adapter host: it gives the cycle's token, the one `--cycle`
  gives, and its line names it as the cycle's token. `tehas plan` and
  `tehas dev` take the session's mint alone on that path and ask the
  GitHub App nothing. The asks the App mints alone (`--access`,
  `--release`, `--login` and `--check`) still refuse with a named
  reason: the App is asked on the direct path only, and the release
  read gets nothing through the upstream. A refused renewal leaves a
  still valid kept token in place until a good renewal replaces it, a
  kept refusal time ahead of the clock or one that does not parse is
  no recent failure, and a cause the host gives prints only in the
  host's fixed words. The push words of `tehas update --check` name
  the path the cycle token is asked along and say what to run there.
  Without the setting everything works as before. (#4421)
