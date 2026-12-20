### Changes

- With `TEHAS_WORK_IMAGES=1`, a factory that stands alone can again read the
  images of an issue. The attachment checker had no token, and every start
  ended with `the issue could not be read for its images, not starting a
  cycle`. It now asks the installed `tehasbot` for the token, for the instance
  the cycle runs for, also where `TEHAS_INSTANCE_DIR` alone names its folder.
  When it has no token, the cycle's log says so. This holds for a public
  repository: the images of a private one do not arrive in this release yet,
  and such an issue starts no cycle with the setting on.
