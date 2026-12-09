### Changes

- The contract now states the embedded annex plugin, the plugin an annex
  carries in its own `plugin/` folder, signed and installed with the
  annex and blessed with it: the operator spec says so, the manifest
  schema gains the fields the annex's release workflow writes
  (`requires.annex`, `repo_id` and `commit`), and the manifest reader
  reads those fields only under the annex, refusing a manifest that names
  them outside one. A manifest under an annex must carry the claim: the
  read there refuses a manifest with no `requires.annex`, a claim value or
  a given release that is not `<major>.<minor>`, and a fixed part named as
  the annex. They are a claim: a plugin's standing comes from what the
  industry vouches for, never from its own manifest (#4479).
- The `requires` object of a manifest is bounded by a count again: at
  most four keys, the parts it needs, one need of an annex by name, and
  the annex claim (#4495).
- The skills command says in its own help which chats `--chat` accepts:
  the wizard, the assistant, the plugin chat, or an annex by its name, on
  the plugin standard's grammar (#4495).
- The manual no longer says an unknown chat refuses a skill: a chat name
  is refused only when it is off that grammar, and a name on it is
  accepted for an annex the host does not have, which industry answers
  (#4495).
