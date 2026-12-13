### Changes

- The host can now answer a read of a project's changes from a cursor:
  the page that lists the changes after the point in time the cursor
  names, oldest first, is admitted beside the pages by position, under
  the same credential and page rules. Its words hold the instance's
  repository alone, as the factory's own search rule reads a
  repository's name, and the two words of its order, `sort` and
  `order`, are held to their words: the time it was made or last
  changed, and up or down. A search that names no repository, or
  another, is refused, so the read never leaves the instance. Part of
  tehas-app/tehas-factory#4897.
