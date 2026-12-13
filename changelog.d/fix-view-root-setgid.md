### Changes

- `bootstrap.sh plugins` now makes the operator's view directory setgid
  (mode 2750), so what the login user writes there takes the operator's
  group and the operator can read the views without any group membership
  change. A run on a host set up before this release raises a view left
  at 0750 to 2750 on its own: run `sudo bootstrap.sh plugins <user>`
  again once.
