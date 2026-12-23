### Changes

- `cargo xtask adapter-vet` accepts the grant `cycle-lend` in the shipped
  plugin entry although the pinned GitHub plugin does not ask for it yet.
  It must stand on the two rows that mint a token, with exactly the
  permissions the factory lends, and the tool prints that it used the
  exception. Any other grant the plugin does not ask for is refused as
  before. `--write` keeps this grant, or stops without writing. The tool
  fails once the plugin asks for the grant itself, so the exception cannot
  stay behind (tehas-app/tehas-plugin-github#371).
