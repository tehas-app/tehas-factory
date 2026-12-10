### Changes

- `sudo ./bootstrap.sh plugins <user> --repo <owner/name>` gives the adapter host its repository: the unit `tehas-ad-<id>.service` carries `Environment=TEHAS_REPO=<owner/name>`, so a host with a route table installed no longer holds the adapter for want of one. Root does not read the login user's settings, so the value comes as the argument, and is held to `owner/name` before anything is read or written: one slash, and each side one or more ASCII letters, digits, dots, dashes and underscores, the rule the adapter host and the settings hold `TEHAS_REPO` to. Any other value, such as one with a space, a newline, a quote, `$`, `%`, `;`, a backslash or a second slash, stops the run and changes nothing. Without `--repo`, a run for a user that has an instance stops before any change and names the command; `sudo ./bootstrap.sh root <user>` takes `--repo` too. `install.sh` prints the plugins command with the instance's `TEHAS_REPO` filled in (tehas-app/tehas-factory#4286).

### Adopter action

Run `sudo ./bootstrap.sh plugins <user> --repo <owner/name>`, with the instance's `TEHAS_REPO`, from root's own copy of the platform at the version the host runs: a run of `plugins` or `root` without `--repo` for a user that has an instance now stops.
