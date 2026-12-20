### Changes

- `tehas update` can now take its releases from a private repository: when
  `TEHAS_RELEASE_REPO` names a repository of the instance's own and the app
  is installed on it, the list and the download ride the app's own token,
  `--to` included. The token goes to GitHub's API host alone, a redirect to
  the file store does not carry it, and a refused or expired token ends the
  read with its cause instead of asking again as nobody. A repository the
  app is not on is still read as nobody, so it has to be public; behind an
  industry the release repository has to be public. Where even the read as
  nobody finds nothing, the update says so, names the cures, and changes
  nothing (tehas-app/tehas-factory#5622).
