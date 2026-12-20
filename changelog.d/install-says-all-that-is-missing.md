### Changes

- `install.sh` and `tehas update` say all that a person has to do when the
  adapter host cannot be restarted. A restart that failed no longer hides that
  root's step is owed too. Where the sudo rule for the restart is missing, root's
  step is named, and no longer a restart through that rule. Where only some of
  the account's five files are missing, a plain `./install.sh` names them, as
  `tehas update` does.
- `tehas setup` no longer asks to install the App on the repository
  `TEHAS_RELEASE_REPO` names. Releases are read without an account, so it says
  that the repository has to be public.
- An update no longer warns that the new version does not know
  `TEHAS_GITHUB_APP_KEY`, `TEHAS_GITHUB_API` or `TEHAS_GITHUB_WRITES_LOG`. It
  still reads them, and the settings name the new ones.
- The manual says what a read-only instance does with a refused `gh` call and
  with the token of `tehas dev --login`, and that a pull request of a person
  whose membership of the organisation is private gets no preview.
