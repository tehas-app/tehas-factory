### Changes

- A release from 2.2 on that does not carry its whole adapter is no longer
  installed without it: `tehas update` stops with 78 before it switches, and
  `install.sh` before its first copy, and both name the missing part and what
  to do. An install from a checkout goes on without the adapter as before, and
  so does the way back to a version before 2.2 (tehas-app/tehas-factory#5088).
- `tehas update --to` a version before 2.2 stops with 78 and changes nothing on
  a factory whose `instance.env` names an upstream. It names the way back:
  on the industry's host take `adapter_client_cert` and `adapter_client_key` out
  of the project's `factory.toml`, commit that, then run `industry factory
  upgrade`. A
  factory that stands alone goes back as before (tehas-app/tehas-factory#5088).
