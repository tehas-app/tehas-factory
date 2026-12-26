### Changes

- `tehas setup` puts what it writes in use whichever way it is run. The installed command starts the `install.sh` of `~/tehas/current`, or of the platform checkout on a host that updates from git, so a new model endpoint, key or model is in force when setup says done. Where there is no `install.sh` to run it says so, changes nothing and exits 78.
- When that `install.sh` fails, `tehas setup` fails too, and says that the settings are written but not in force yet and which command puts them in force.
- `tehas setup` in a shell whose `TEHAS_INSTANCE_DIR` names another folder than the factory's units read changes nothing, names both folders and exits 78.
- A cycle or session that already runs keeps the old endpoint and key to its end, also after setup says done.
- The dispatcher, a cycle, a planning turn and a session start only while the installed model list gives each key to the endpoints the instance's `models.json` gives it to. Otherwise they stop with 78, and the line names the command that puts the instance's list in use. An endpoint without a key is not compared.
- On a factory that an industry runs, `tehas setup` says that the industry writes its own model gateway back at its next upgrade.
- `tehas refresh` in a shell that has not read `env.sh` says so and names the file.
- `install.sh` asks for `bootstrap.sh user` when a pin in `versions.env` has another value, and no longer when only a comment in it changed.
- The line `provider retry:` of a cycle's log gives the `httpIdleTimeoutMs` that is in force: one that a product nests under `retry.provider`, where Pi does not read it, is no longer shown.

### Adopter action

After an endpoint, the name of its key or a model changes in the instance's `models.json`, by hand or by a `git pull` of the instance's folder, run `~/tehas/current/install.sh`, or `~/tehas/platform/install.sh` on a host that updates from git. On a factory that an industry runs, make the change in the industry's settings and run `sudo industry factory create <name>` on the industry's host. Until then the dispatcher stops with 78 where an endpoint that has a key, or the name of its key, changed; any other change is not in use yet.
