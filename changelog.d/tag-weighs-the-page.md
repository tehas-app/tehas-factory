### Changes

- `scripts/tag-release.sh` weighs the page that will be published, not the whole
  section of the changelog, so a release with a long list of changes is tagged.
  It still refuses a page that is too long for github.com before it tags.
