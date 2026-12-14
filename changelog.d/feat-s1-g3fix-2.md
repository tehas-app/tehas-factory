### Changes

- A first `tehas setup` with an upstream named can now clone the product
  repository on a host that was set up by bootstrap.sh: the run carries the
  adapter host's socket directory, read from the file bootstrap.sh wrote,
  into the commands that ask the factory's gh for a token, so the clone's
  mint reaches the host instead of dying on the clone. A run with an
  assignee set likewise asks the factory once the gh shim stands, so a
  valid TEHAS_ASSIGNEE no longer stops a fresh upstream setup.
