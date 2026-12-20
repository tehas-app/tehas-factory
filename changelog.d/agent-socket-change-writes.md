### Changes

- The socket that an adapter host opens for the agent's account
  (`TEHAS_ADAPTER_AGENT_UID`) also serves these writes on pull requests: open,
  edit, label, unlabel, comment and close. It serves no merge, no version bump
  and no tag, and it gives no token.
- With `TEHAS_ADAPTER_UPSTREAM` set, calls with the scope word `agent` are sent
  now, with the repository's contents read only. The industry has to know that
  word, from v2.2.0-beta.2 on.
