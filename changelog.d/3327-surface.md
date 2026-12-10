### Changes

- `TEHAS_ADAPTER` is the adapter's selector, not a switch: unset or empty
  runs the adapter the release names as its default, through the adapter
  host, and this release takes no other value. Any value, `on`, `off`, `1`
  and `0` among them, stops every command with 78 that names the setting and
  says why. Its row in `api/settings-rules.json` has the new rule
  `selector` and no default. Values are only added within 2.x, and a value
  once taken never changes its meaning (#3327).
- The upstream settings of the adapter (`TEHAS_ADAPTER_UPSTREAM`,
  `TEHAS_ADAPTER_UPSTREAM_SPKI`, `TEHAS_ADAPTER_UPSTREAM_CERT`,
  `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, `TEHAS_ADAPTER_EGRESS_DENY` and
  `TEHAS_PLUGIN_ORIGINS_<NAME>`) belong to a building feature of their own,
  `adapter-upstream`: a line of one stops every command with 78 that names
  it, and `tehas api --json` lists `"adapter-upstream": false` in `flags`
  (#3327).
- The dispatcher, the cycle supervisor, the MCP server and the plugins' gate
  take their ports from the adapter host only where it is installed and the
  operator names its socket directory in `TEHAS_ADAPTER_SOCK_DIR`;
  otherwise they read GitHub directly. A release installs the adapter host
  and sets the directory nowhere; a checkout installs none. A directory
  named empty, or an adapter host there that cannot be reached, stops them
  with 78 and says why (#3327).
- `tehas github check` and `tehas github writes` keep their names and exit
  statuses; status 1 also says the adapter cannot run now. From 2.1
  `tehas github writes` refuses with 1 and a reason in plain words, and its
  name goes in 3.0 (`api/frozen-2.x.txt`) (#3327).

### Adopter action

Take out any `TEHAS_ADAPTER` line that holds a value and leave the setting unset: a line of any value, `on`, `off`, `1` and `0` among them, now stops every command with 78. Stop reading `tehas github writes`: from 2.1 it refuses with 1 and says why.
