### Changes

- The pinned npm tree of Pi takes ws 8.23.4, past two advisories of 31 December (GHSA-25qv-j4h4-x525, GHSA-8862-65x6-997w), as the check of the lockfiles asks. Both tell of a peer that can hold up the program it is connected to; neither tells of a secret or of code that runs. Pi stays at 1.10.0. The `pi` program has a copy of ws of its own inside its bundle, older than 8.23, and the clone of pi-rukas on a host has one too, 8.20.1 with pi-rukas 3.0.1, both from before the cure; this does not change them, and they stay until a new version of each. An update builds the sandbox image anew with the tree. The tree that the host itself has stays as it is until `bootstrap.sh user` runs, which `tehas update` does not do.

### Adopter action

For a factory without an industry; behind one, the industry's upgrade of the factory does this step itself. The update leaves the host's tree of Pi as it was. When the update has finished and no cycle runs, run as the factory's user the line that the update printed after `later:`. On a host installed from a release it is

```
~/tehas/current/bootstrap.sh user
```

and on one installed from a checkout `~/tehas/platform/bootstrap.sh user`. Until then `install.sh --check` from the same folder says `Dependencies: NOT OK` and names pi as `not the pinned tree`. See that it worked: it says `Dependencies: OK` afterwards.
