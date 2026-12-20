### Changes

- `tehas update` can now take its releases from a private repository: when
  `TEHAS_RELEASE_REPO` names a repository of the instance's own and the app
  is installed on it, the list and the download ride the app's own token,
  `--to` included. The token goes to GitHub's API host alone, a redirect to
  the file store does not carry it, and a refused or expired token ends the
  read with its cause instead of asking again as nobody. A repository the
  app is not on is still read as nobody, so it has to be public; behind an
  industry the release repository has to be public. A token that cannot be
  had for another cause is named on a warning line and the read goes out as
  nobody once, so a public repository still updates. Where even the read as
  nobody finds nothing, the update says so, names the cures, and changes
  nothing (tehas-app/tehas-factory#5622).
- This ends the known issue of v2.2.0-beta.1 that tehas 2.2 could not read
  releases from a private repository. A host on v2.2.0-beta.1 whose release
  repository is private takes this release by the installer, from the
  release's files fetched with `gh release download` into a directory:
  `sudo sh install --from <dir> --version <tag> <user>`, as "The installer"
  on the page Releases and polyfills says. The update of v2.2.0-beta.1 still reads the
  releases without an account, so there it still says `there is no public
  repository <owner/name>`, exits 1 and installs nothing
  (tehas-app/tehas-factory#5622).
