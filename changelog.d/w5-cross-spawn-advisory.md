### Changes

- The pinned Pi npm tree no longer ships cross-spawn 7.0.6, which
  carries a published advisory with a critical score (GHSA-ghv9-86vm-4v8m,
  fixed upstream in 7.1.0). Its lockfile now fixes cross-spawn 7.1.0.

### Adopter action

After updating, run `bootstrap.sh user` as the tehas user. The update
prints `later: <checkout>/bootstrap.sh user` because versions.env
changed with the lockfile: that run moves the installed pi tree to the
new one. Until it runs, `tehas update --check` says Dependencies: NOT
OK.
