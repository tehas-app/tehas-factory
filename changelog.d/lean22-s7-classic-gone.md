### Changes

- A cycle can no longer run classic: the old driver's code is gone, and
  lean has been the only driver a factory runs. An approval record that
  names driver classic starts nothing and is refused with the same 2.2
  words the settings line, the flag and the label get: the lean driver is
  the only driver since 2.2. The words `classic` and `tehas:classic` stay
  in the rules file, the contract and the label set as inert names, and
  old runs keep their driver word in the history and the analytics.

### Adopter action

A standing approval that names driver classic starts nothing until it is
raised again: an account named in `TEHAS_ALLOWED_LABELERS` approves the
issue once more, and the start then runs lean. An issue carrying
`tehas:classic` says why nothing starts until such an account takes the
label off.
