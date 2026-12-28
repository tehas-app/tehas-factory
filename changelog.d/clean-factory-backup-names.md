### Changes

- Two backups of the store in the same second never share a name: the second takes the next one, where it could fail with "cannot make the backup". A `store migrate` that finds the store already migrated by another leaves no copy of the new store under the old schema's name.
