### Changes

- The run of the agent that is to resolve a pull request's conflict, which
  nothing starts yet, is given no key of a model and no network. The program on
  the host that starts it asks the model for it, one model at one address, and
  keeps the key.
