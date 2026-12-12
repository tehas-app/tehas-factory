### Changes

- `tehas plugin --json` now shows the vetted serial of the adapter: the serial of the signed vetted list the host accepted when it has an entry for the adapter and the commit the release pins; before that, the `list_serial` of the default entry for the adapter and the commit the release pins; null when neither does. The row matches by plugin and the pinned commit, never by repository, and no accepted signed list is read on this path yet (#3345).
