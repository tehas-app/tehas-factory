### Changes

- The build of the adapter host's typed bindings no longer depends on a
  copy of the world left standing by an earlier build. The recipe that
  makes that copy named only the world's own files as reasons to run
  again, so a checkout that arrived without the copy on a runner with a
  warm build cache never got one, and the bindings failed over the
  missing directory. The recipe now answers for the copy it makes: the
  copy missing from the tree calls the recipe back, so a fresh checkout
  builds on a warm cache as it always did on a cold one.
  Fixes tehas-app/tehas-factory#4940.
