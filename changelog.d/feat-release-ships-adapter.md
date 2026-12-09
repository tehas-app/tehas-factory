### Changes

- A release carries the adapter host, `libexec/tehas-adapter`, and its
  component, `libexec/adapter/adapter.wasm`. The component is the one the
  github plugin released, never built by the factory: its tag and hashes
  are pinned in `api/adapter/component.pin`, and the pack refuses a
  component whose hash is not the pin's or that is not of the adapter's
  world. `install.sh` installs both only while the adapter feature is on,
  which a release still refuses.
