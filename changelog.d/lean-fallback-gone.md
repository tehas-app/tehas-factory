### Changes

- The classic start that followed a lean run which lean declined is gone.
  Only 2.3.0-alpha.2 had it. An issue that lean declines before any model
  call waits for a person, whoever chose lean. Classic stays the default
  driver.
- A state store that 2.3.0-alpha.2 made or migrated is refused, with exit 78
  and what to do, and nothing recorded in it changes. That alpha gave the
  schema number 36 to a change no other release has, so such a store passed for
  an ordinary one and stayed without a column the dispatcher's polls write.
  `tehas update` stops before it installs anything.

### Adopter action

Only for a host that ran 2.3.0-alpha.2 and has not put its store back since, also
one on a 2.2 release now: this release refuses its store. Before you update to
it, go to v2.2.2. That alpha was a tag and never a published release, so
expect a host still on it to run from a checkout, with no `~/tehas/current`: do
steps 1 and 2 of "Move a checkout host to releases" in the host page first. Then
run `tehas update --to v2.2.2`, and there put back the copy from before the update to
that alpha, the `tehas-35-<time>.db` in `~/tehas/state/backup` that has a
`tehas-36-<time>.db` of the same time. What the host recorded since then is lost.
A host has that copy when it came to the alpha from 2.0, 2.1 or 2.3.0-alpha.1. A
host first installed at that alpha has none and starts again with an empty store.
The steps for both are in the operating page, under "A host that ran
2.3.0-alpha.2".
