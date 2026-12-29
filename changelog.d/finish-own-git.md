### Changes

- A finish refuses a kept workspace whose `.git` holds `commondir`, `objects/info/alternates` or a link, other than among the hooks or as `info/exclude`. It names what it found, and the workspace stays.
