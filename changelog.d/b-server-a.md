### Changes

- The health file (`live/health.json`, `/health`) says what a run could not read: `checks.unknown` names `output`, `queue`, `cycles`, `demand`, `harness` or `manager` when what stands there is not known to be so. An empty `checks.cycles` beside a `cycles` in that list does not mean that no cycle runs, and the status is then `warn` and no longer `pass`, in `tehas status` and the MCP tool `factory_status` too, which also says `stale` true. The key is left out when everything was read (#5939).
