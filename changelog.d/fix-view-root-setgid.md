### Changes

- `bootstrap.sh plugins` now makes the operator's view directory setgid
  (mode 2750), so what the login user writes there takes the operator's
  group and the operator can read the views without any group membership
  change. The mode 2750, owned by the login user with group `tehas-op-<id>`,
  is exactly the view root core accepts: core refuses one that is not
  setgid, that has group write or any bit for others, that is a link, or
  that is missing. What already stood in the view before a run keeps its
  old group until core writes the view again (tehas-app/tehas-factory#4807).

### Adopter action

A host set up before this release has its view at 0750: run
`sudo ./bootstrap.sh plugins <user>` once and the view becomes 2750.
