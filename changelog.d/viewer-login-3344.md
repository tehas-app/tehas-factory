### Changes

- The plugin API now holds the rules of the signed-in login for a
  pressed run (tehas-app/tehas-factory#3344): a `viewer` carries the
  checked session's login and no more, a run that has one is left with
  no `keep` and no `model` in its grants and with no `keep`, `record`,
  `issue:*`, `model:`, `http` or `net:` words in a grants line, and its
  result is never the shared output other people see. A viewer's login
  is now private and read through `Viewer::login()` (it was a public
  field in the 2.1 betas). Reading a ctx now refuses a `viewer` on any
  trigger but a press. Nothing else is wired into a run yet: the press
  runner takes these up when it is built.
