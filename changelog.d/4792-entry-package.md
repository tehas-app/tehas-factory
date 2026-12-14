### Changes

- `tehas update` now fetches the package of each default entry of the
  release before it moves any code. The package is read over https from
  the entry's own repository, at the tag of the entry's own version,
  under the name the published packages use, and with no credential:
  the anonymous read is the only one asked, and a repository that
  refuses it ends the run instead of being asked again with a token.
  The staged package is unpacked under firm bounds: plain files only,
  no links or hard links, no absolute or parent paths, nothing outside
  the dist area but the package's own two root marks, and within size
  limits. The files under `dist/` are
  hashed by the same listing rule that draws the entry's dist hash,
  and must be the files the entry's own dist hash names. A package
  that holds no dist file at all is refused too, as is any file that
  stands outside the dist area. The check runs while the update still
  holds its lock and has stopped and started nothing of the host, so a
  package that
  is not the one its entry names, or one that cannot be fetched,
  refuses the run with a reason that names the package and the
  disagreement, and no unit is restarted. With the plugins feature off
  the update asks the entries' repositories nothing
  (tehas-app/tehas-factory#4792).
