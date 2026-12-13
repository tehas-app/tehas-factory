### Changes

- The host's located read rule admits the two account reads the plugin
  asks wait on: the account of a number by its account id, and the
  account of a name by its login. Each is a read alone, a single account
  segment under the user paths, credential gated as the repository reads
  are. Writes to those paths, anything deeper than the account segment,
  and every other shape stay refused as before. With the rule in place
  the plugin can answer what a person stands as to a project, who may be
  assigned, and what an account is, each after resolving a login or an
  id as the factory itself resolves them; the plugin's own mirror of the
  rule travels with its rounds.
