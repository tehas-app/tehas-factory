### Changes

- A request for the classic driver is now refused with a clear line. A
  `TEHAS_DRIVER=classic` line, a `tehas:classic` label applied by an allowed
  account, and `tehas work --driver classic` each stop with a line that says
  the lean driver is the only driver since 2.2, and says the next step: take
  the line out, use the lean word, or take the label off. The old words stay
  in the contract as inert names, so nothing is renamed and the label set
  keeps `tehas:classic`. An approval record that names driver classic, as a
  start approved before 2.2 does, still runs classic until the classic code
  goes in a later 2.2 step.

### Adopter action

An instance whose `instance.env` carries a `TEHAS_DRIVER=classic` line must
take that line out or set it to `lean`: the line now stops every command
with exit 78. An issue that carries the `tehas:classic` label starts nothing
until a person of `TEHAS_ALLOWED_LABELERS` takes it off; the issue's own
comment says why.
