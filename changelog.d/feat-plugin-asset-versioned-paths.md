### Changes

- The plugin gate serves a view's files also under
  `/_v/<version>/`, the version being the start of the plugin's pinned
  commit, and the kit under `/_kit/_v/<version>/`, the version being the
  start of the sha256 of the kit's manifest. Files there are kept by the
  browser (`private, max-age=31536000, immutable`); pages and plain paths
  stay `private, no-store`. A navigation to a view's plain path is sent on
  to its versioned path, and a 2.x page's import map names the kit at its
  version. A path under a version that is not installed is 404, so a page
  left open across a plugin's or tehas's update fails visibly and a
  reload fixes it, instead of running old scripts against new files.

### Adopter action

Plugin authors: reference a view's own files with relative URLs
(`app.js`, `./style.css`) to have them cached and versioned. Root paths
such as `/app.js` still work but load again on every page.
