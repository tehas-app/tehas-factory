### Changes

- When two `store migrate` run at once over an empty store, the second no longer
  says that the store is corrupt. It may still say that the database is busy;
  the same command then goes through.
