### Changes

- The socket that an adapter host opens for the agent's account
  (`TEHAS_ADAPTER_AGENT_UID`) also serves these writes on pull requests: open,
  edit, label, unlabel, comment and close. It serves no merge, no version bump
  and no tag, and it gives no token.
- With `TEHAS_ADAPTER_UPSTREAM` set, calls on that socket reach GitHub. They
  ask for the host's own permissions with the repository's contents read only.
  Before, such a call was held and never sent.
