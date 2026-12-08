### Changes

- A lean start now needs a sandbox image of pi-rukas 1.0.0 or later. On an
  older image, or one whose version cannot be read, the start is refused and
  parked as a lean start the image cannot run, and the park names 1.0.0.
  Classic is not affected.
- A lean run whose direct attempt kept no change, `direct-empty`, now parks
  with tehas's own words for that end: nothing was built, and what a person
  can do about it. The words for the retired frozen-test route's
  `red-test-gap` end are gone, as that end cannot occur on 1.0.

### Adopter action

To run lean, rebuild the sandbox image on pi-rukas 1.0.0 or later, for
example with `tehas update` once the image for the followed release is
1.0.0 or later.
