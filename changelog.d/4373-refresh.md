### Changes

- Where the site is the operator's, the refresh of a pull request now
  asks the operator's site for its work instead of running `gh`: the
  list of pull requests marked `tehas:refreshing`, the label events of
  those pull requests and of an issue whose last start predates a newer
  label, and the pull request a refresh request names. A poll on such a
  host now runs no `gh` at all, and its record counts these reads among
  the site calls, as it counts the others.
