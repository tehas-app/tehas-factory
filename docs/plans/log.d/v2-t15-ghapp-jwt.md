| 2026-11-30 | T15 (#3585): the GitHub App test reads the JWT claims with serde_json in Rust (the jq program `@base64d \| fromjson` and its padding dance go); the API host and gh's users-id question, read from console/tests/github_words, leave update_release.rs, common/mod.rs and update/mod.rs; github-rest 542 to 539 | v2/t15-ghapp-jwt |

Red demos, each against a sabotaged source, restored after. The ported case is
the JWT claim read of `with_no_token_kept_one_is_made_kept_with_mode_600_and_printed`;
the stub word is held by the two ids tests.

1. iss. `console/ops/src/github.rs`: `"iss":"{id}"` to `"iss":"0000000"`.
   `left: String("0000000"), right: "5452597"` — FAILED.
2. expiry. `now + 540` to `now + 600` (the JWT then lasts 660 seconds).
   `panicked at tests/github_app.rs: the JWT lasts 1796036654 - 1796035994
   seconds` — FAILED.
3. issue time. `now - 60` to `now + 60` (issued in the future).
   `panicked at tests/github_app.rs: the JWT is issued later than now` — FAILED.
4. The stub word, common half. `gh_stub` given `github_words::user_id("nobody")`
   instead of the `*` login. `ids_record_with_no_gh_token_asks_gh_with_a_token_made_from_the_key`:
   `its answer held no id`, rc 78 where 0 was owed — FAILED.
5. The stub word, update half. Same sabotage in `update/mod.rs` `gh()`.
   `an_update_asks_github_for_the_ids_and_runs_on_when_they_are_the_recorded_ones`:
   same words, rc 78 — FAILED.

The nit's last words about the pages log: the stub records `"${*##* }"`, which
bash applies per argument (each parameter loses its part up to its last
space), not only the last argument: the log line keeps the whole call except
the `Accept: ` prefix. The comment says what is true — the test counts the
page's query alone, and the case match over all of curl's arguments is what
holds the request to GitHub's path.
