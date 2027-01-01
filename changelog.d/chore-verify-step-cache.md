### Changes

- `scripts/verify.sh` replays a long step that passed before on the same inputs instead of running it again: the workspace's tests, the documentation tests, each shell test file and the front page's tests. Its line says `(kept: passed at <time> on the same inputs)`. The laws that use the host's service manager and the heavy install, update and bootstrap shell tests always run, and `TEHAS_VERIFY_FRESH=1` replays nothing, as in CI.
