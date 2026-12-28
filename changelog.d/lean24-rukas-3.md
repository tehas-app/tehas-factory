### Changes

- A checkout follows pi-rukas's 3.0 line (`PI_RUKAS_FOLLOW=release:3.0`): it
  gets every new pi-rukas 3.0.Z at its next `tehas update`, and a 3.1 or a 4.0
  waits for a tehas change. An instance that names `release:2`, or a minor of it
  from 2.2 on, keeps that line, and a cycle still runs on an image of 2.2.0 or later.
- pi-rukas 3.0 has no `PI_ENSEMBLE_LEAN_DETECT_VERIFY` and no
  `PI_ENSEMBLE_LEAN_DIRECT_PROOF_FIX`. tehas sets neither.

### Adopter action

Take the two settings out of `instance.env` if yours has one of them, whatever
its value: on pi-rukas 3.0 a start that sets one is refused and parked, and the
update does not look for them. "Before updating to 2.4: classic goes" on the
manual's page of `tehas update` lists every setting that pi-rukas 1.0 took and
3.0 does not. A repository that relied on
`PI_ENSEMBLE_LEAN_DETECT_VERIFY` states its test commands in `.pi/work.json`.
