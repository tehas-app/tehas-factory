### Changes

- The MCP tools `factory_sessions` and `factory_session` say of a work run whose fault its end was, `faultClass`, and whether a retry may help, `retry`, in the words of `tehas history --json`. Both are left out where the end has no such word and on a run from before 2.4 (#5940).
