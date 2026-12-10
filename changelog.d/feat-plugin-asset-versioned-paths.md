### Changes

- The plugin gate serves a view's files also under `/_v/<version>/`, and
  the kit under `/_kit/_v/<version>/`. A view's version is a digest of the
  view's contents, 16 lower-case hex digits, made when a refresh puts a new
  view in place, so a refresh that changes any file changes it. The kit's
  version is the start of the sha256 of the kit's manifest. A file there
  is sent with a `Cache-Control` of `private`, `immutable` and a `max-age`
  of one year, and `Vary: Cookie`; whether a browser reuses it inside a view's sandboxed
  frame has not yet been seen. Pages and plain paths stay
  `private, no-store`, and so does a kit file whose bytes do not match its
  manifest line. A navigation to a view's plain path, or to a version that
  is not installed, is sent on to the installed version's path; a fetch of
  a version that is not installed is 404. A view's relative address of the
  kit, `_kit/island.js`, is sent on to the kit at its version. A view put
  in place by an earlier tehas has no version and is served at its plain
  paths until its next refresh.

### Adopter action

Plugin authors: a view page's own address, and so `location.pathname`,
now starts `/_v/<version>/`; code that reads the path must allow for that
prefix. Reference a view's own files with relative URLs (`app.js`,
`./style.css`) to have them served under the version. Root paths such as
`/app.js` still work but load again on every page.
