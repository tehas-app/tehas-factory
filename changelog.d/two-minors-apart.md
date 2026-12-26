### Changes

- `scripts/tag-release.sh` keeps the work of two minors apart. It makes no tag
  of a later minor on `main` while the minor before it has a prerelease and no
  final, and names the branch to use. It makes no tag of an older minor on a
  commit that has the frozen names of a later one. The page on releases says
  that the branch of a minor is merged into `main`, never squashed.
