### Changes

- With an upstream named, every part of the factory now agrees on the bot it
  acts as. The preview chooser, a preview run and its verdicts, the push
  fault a cycle records and the dispatcher's push probe all answer the bot
  login the settings give, the line the manager writes in instance.env, and
  none of them reads the older login kept in
  state/github/login of its own accord. Without an upstream that file
  answers as before.
