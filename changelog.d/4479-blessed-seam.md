### Changes

- One source in the host answers whether a plugin's repository is
  blessed: it reads the release's blessed list, `api/plugins-blessed`,
  of immutable repository ids. A vetted entry's blessed mark counts
  only for a repository that file names by its immutable id, an absent
  or empty list blesses nobody, and a list with a malformed line is
  refused whole, blessing nobody (#4479).
