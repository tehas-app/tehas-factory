### Changes

- The vetted module answers whether a plugin's repository is blessed
  through one source, the reader of the release's blessed list of
  immutable repository ids. A vetted entry's blessed mark counts only
  for a repository that list names by its immutable id; an absent or
  empty list blesses nobody, and a list with a malformed line is
  refused whole, blessing nobody. The plugin gate calls it when the
  plugin switch opens (tehas-app/tehas-factory#4497) (#4479).
