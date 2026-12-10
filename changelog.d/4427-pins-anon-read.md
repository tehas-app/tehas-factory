### Changes

- The pins step of a tag run gives a slow page of releases more time: it stopped on `cannot read cli/cli: timed out` while GitHub answered. It reads each tool's releases without a credential, a page of a hundred releases at a time, and a page of cli/cli's is about 4 MB; each such read of GitHub's API was held to 30 seconds, so a slower link to GitHub timed out. An anonymous read of the API now has 120 seconds a page. That cause is inferred from the code and a fake GitHub, not measured on the runner that failed; a connect that stalls past its 10 seconds also ends as `timed out`, and this change does not touch that case. `tehas update` and the platform read hold their anonymous reads to their own 60 seconds in all. An update download's first read, of the release, may take up to its 120 seconds before the file's fetch, both inside the download's 600 seconds, which also hold all of its files. When GitHub limits the runner's address, the step now says so with the time it is asked again after: `cannot read cli/cli: GitHub limits reads from this address with no credential; try again after <time>`, where it said `the budget is spent until later`. The time is GitHub's reset for a spent budget, a secondary limit's wait, or a minute where GitHub named none (tehas-app/tehas-factory#4427).

### Adopter action

None.
