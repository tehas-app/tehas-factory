### Changes

- The adapter now refuses a code host remote whose path is not the instance's repository, for a fetch or a push. A `tehas-cycle finish` that meets such a remote, and a preview run whose fetch remote is refused, end with the configuration error exit and nothing cloned.
