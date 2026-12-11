### Changes

- The adapter host now knows the factory's own account from the
  instance's records: the dispatcher, the cycle supervisor and the
  plugins' gate name the bot's user id from `state/account-ids` with each
  handle they open, and only a bot with that id is the factory's own.
  Before, the factory did not see its own comments and pull requests on
  an instance served by a plugin. A plugin that names an account the
  factory's own itself is refused, and a comment is edited only where
  the plugin reads it as the factory's own (#3327).
