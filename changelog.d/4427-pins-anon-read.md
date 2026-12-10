### Changes

- The pins step of a tag run no longer stops on `cannot read cli/cli: timed out` while GitHub answers. It reads each tool's releases without a credential, a page of a hundred releases at a time, and a page of cli/cli's is about 4 MB; each such read of GitHub's API was held to 30 seconds, so a slower link to GitHub timed out. An anonymous read of the API now has 120 seconds. When the anonymous budget of the runner's address is spent, the step now says so, with when it resets as GitHub gave it: `cannot read cli/cli: the anonymous budget of this address is spent; it resets at <time>`, where it said `the budget is spent until later` (tehas-app/tehas-factory#4427).

### Adopter action

None.
