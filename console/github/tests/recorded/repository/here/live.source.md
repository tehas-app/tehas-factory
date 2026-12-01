# The repository's name, recorded live

`live.json` is GitHub's answer to the question of the repository's name,
the one `GitHub::confirm_here` asks before a write (`GitHub::ask_name`):

    query($owner: String!, $name: String!) { repository(owner: $owner, name: $name) { databaseId nameWithOwner } }

with `owner=tehas-app` and `name=tehas-factory`. The answer names this
repository: databaseId 1411216280, nameWithOwner tehas-app/tehas-factory.

Captured on 2026-11-28 with `gh api graphql` against the real repository
tehas-app/tehas-factory, from two independent accounts whose answers agreed
byte for byte, per the PM ruling of 2026-11-28 to record the answer that
today only hand-made consts give. The bytes are those answers exactly:
91 bytes, no trailing newline, sha256
e8bc4455449e9ecc02b036758fca4140ee3f19e5a2e3e80f3fb7fc0e4e8016e3.

`the_repositories_name_answer_is_recorded_live` in
`tests/blueprint_writes.rs` replays it: the write port's open confirms the
repository against these bytes and then posts. No test reaches the network.
