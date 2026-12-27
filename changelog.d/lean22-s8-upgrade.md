### Changes

- **Every host switches to lean.** Up to 2.3 a host ran the classic
  driver and lean was still being built; in 2.4 lean ships, is on, and is the
  only driver a factory runs. `tehas update` brings
  the switch; no setting of the old default needs replacing, because there is
  no longer a default to choose.
- **The cycle image runs the lean work.** An image that cannot run
  `work-lean`, a pi-rukas before v0.16.0 or one whose version cannot be
  read, is 78 and the cycle is parked with what to do; tehas starts nothing
  in its place. The release's vetted image builds and smokes on the lean
  work: the build roots that asked the classic driver went with it.
- **History keeps its words.** Old runs keep their classic driver word, and
  history and analytics keep reading it; that reading is pinned in a test
  and named on the analytics page. The words `classic` and `tehas:classic`
  keep their names in the rules, the contract and the label set as inert
  names, so nothing is renamed and no old label breaks a host silently.

### Adopter action

Before the update, read "Before updating to 2.4: classic goes" on the manual's
page of `tehas update`: it lists what to do first, and the way back to 2.3.

A start runs lean on a spec: a start with no driver label runs
`pi-rukas-headless work-lean` when the issue's text holds a `pi-spec v1`
block; with none the poll starts nothing, takes `tehas:ready` off and says
why once. An issue that classic started without a spec needs one now:
write the block into the issue, or let a plan written over it hold the block
pi-rukas assembled for it. The `tehas:lean` label from an allowlisted
account still binds the driver in the record, and a record that names none
is read as lean. Three classic asks are refused, each with its next step:
take a `TEHAS_DRIVER=classic` line out or set it to `lean` (the line stops
every command with 78); take a `tehas:classic` label off through an account
named in `TEHAS_ALLOWED_LABELERS` (nothing starts while it is on, and the
issue's own comment says why); raise again a standing approval whose record
names driver classic (raising it once more starts lean).
