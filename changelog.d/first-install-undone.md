### Changes

- A first install from a release that stopped before it installed anything no
  longer leaves its line in `~/tehas/state/release-history` and its tree in
  `~/tehas/versions`. The clean up of old versions counted it as one of the
  last three, though it never ran on the host.
