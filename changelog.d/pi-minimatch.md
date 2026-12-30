### Changes

- The pinned npm tree of Pi takes minimatch 11.0.25, as the check of the lockfiles asks. Pi stays at 1.10.0, and the `pi` program itself is not changed by this. An update builds the sandbox image anew with the tree. The tree that the host itself has stays as it is until `bootstrap.sh user` runs, which `tehas update` does not do.

### Adopter action

For a factory without an industry; behind one, the industry's upgrade of the factory does this step itself. The update leaves the host's tree of Pi as it was, and `install.sh --check` then says `Dependencies: NOT OK` and names pi as `not the pinned tree`. When the update has finished and no cycle runs, run as the factory's user the line that the update printed after `later:`:

```
cd ~/tehas/platform && ./bootstrap.sh user
```

See that it worked: `install.sh --check` says `Dependencies: OK`.
