### Changes

- `store migrate` writes its backup as `<name>.part` and names it once it is
  whole, so a run that is killed leaves no part of a copy under the name of a
  backup.
