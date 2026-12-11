### Changes

- The adapter host can reach its supplier through an upstream. `TEHAS_ADAPTER_UPSTREAM` names the upstream as `https://<host>` or `https://<host>:<port>`, a lower case name and no address, and `TEHAS_ADAPTER_UPSTREAM_SPKI` holds one or two pinned sha256 of the upstream's public key, in lower case hex split by one space. The host shows the upstream its client certificate and key, which it takes from the systemd credentials `upstream-cert` and `upstream-key`. With `TEHAS_ADAPTER_UPSTREAM` unset, empty or `direct` the host keeps the direct path, as before. A value it cannot use, a space or a line end in it included, stops the host at start and names the setting, never its value; so does a client certificate or key that is missing or malformed. A client certificate outside its dates does not stop the host: it says so at start, and every call to the upstream is held (tehas-app/tehas-factory#4421).

### Adopter action

None.
