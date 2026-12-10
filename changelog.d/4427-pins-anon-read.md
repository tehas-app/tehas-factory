### Changes

- The pins step of a tag run no longer stops on `cannot read cli/cli: timed out` while GitHub answers. It reads each tool's releases without a credential, a page of a hundred releases at a time, and a page of cli/cli's is about 4 MB; each such read of GitHub's API was held to 30 seconds, so a slower link to GitHub timed out. An anonymous read of the API now has 120 seconds. When GitHub limits the runner's address, the step now says so with the time it is asked again after: `cannot read cli/cli: GitHub limits reads from this address with no credential; try again after <time>`, where it said `the budget is spent until later`. The time is GitHub's reset for a spent budget, a secondary limit's wait, or a minute where GitHub named none (tehas-app/tehas-factory#4427).

### Adopter action

None.
