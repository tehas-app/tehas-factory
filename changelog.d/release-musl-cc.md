### Changes

- The release builds the static programs, the MCP server and the front, with
  musl's C compiler: the MCP server reaches wasmtime, whose build compiles C,
  and the release of v2.1.0-alpha.4 stopped there. The release gate now builds
  what the release builds, with the same script on the same kind of runner, so
  it can no longer pass a commit the release cannot build.

### Adopter action

None for a host that installs a release. A release built by hand, with
`scripts/build-programs.sh`, needs musl-tools.
An install from a checkout builds the MCP server static too, so it needs
musl-tools as well: without musl-gcc, `install.sh` now stops before it
builds, with one line that says to install musl-tools, and installs
nothing. `bootstrap.sh` installs musl-tools.
