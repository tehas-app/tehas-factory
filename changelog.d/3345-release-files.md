### Changes

- Each release now publishes two files beside the archives and their
  signatures: `plugins-default`, the release's default vetted entries
  (`api/plugins-default`), and `plugins-blessed`, its blessed list of
  immutable repository ids (`api/plugins-blessed`), each with a `.minisig`
  signed with the release key. A chain run of another repository can read
  the adapter's default entry and the blessed list from a release alone.
  The tag step now refuses a head that does not carry both files, or
  carries one that does not parse, so no release is made without both
  (tehas-app/tehas-factory#3345).

### Adopter action

None.
