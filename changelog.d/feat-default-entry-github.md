### Changes

- A vetted entry may now name a pre-release version. A tag like `v1.0.0-rc.6` or `v1.0.0-beta.4` reads, and its entry stands beside a release entry. Nothing else widens: no other pre-release word, no second suffix, no build metadata and no `v` on a version. A pre-release sorts below its release, beta below rc, and its number compares as a number, so the release memory and the minor bump rule see it where it stands.
