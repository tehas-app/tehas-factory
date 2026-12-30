### Changes

- `GET /v1/issues/{n}/stop` of the read interface says an outage of the model's provider under two names, `providerOutage` and `provider`, which are always the same. `provider` is the name that the schema of v2.4.0-alpha.3 had. It is deprecated and goes in 3.0: read `providerOutage`.
- `flags.read-interface` in what `tehas api --json` prints is always there, and its schema does not require it, as in v2.4.0-alpha.3. A program goes by the word `read-interface` in `features`.
