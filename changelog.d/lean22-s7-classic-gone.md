### Changes

- A cycle can no longer run classic: the old driver's code is gone, and lean
  is the only driver a factory runs. An approval that was given before 2.4
  names no driver. Whatever goes on from it, an answered retry, the retry
  after a provider outage or a refresh, runs lean by the rule of a new start:
  without a `pi-spec v1` block in the issue's text nothing starts, and the
  issue says what is missing. An approval record that names driver classic
  starts nothing and is refused with the same words the settings line, the
  flag and the label get. The words `classic` and `tehas:classic` stay
  in the rules file, the contract and the label set as inert names, and
  old runs keep their driver word in the history and the analytics.

### Adopter action

Write a `pi-spec v1` block into each issue that a retry or a refresh should
still go on with, then have an account named in `TEHAS_ALLOWED_LABELERS`
apply `tehas:ready` to it: the text changed, so the older approval no longer
covers it. An approval that names driver classic is raised again the same
way. An issue carrying `tehas:classic` says why nothing starts until such an
account takes the label off.
