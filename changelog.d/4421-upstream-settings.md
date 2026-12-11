### Changes

- The settings of the adapter's upstream now have their shapes:
  `TEHAS_ADAPTER_UPSTREAM` an https address or `direct` for none, and
  `TEHAS_ADAPTER_UPSTREAM_SPKI` one or two sha256 pins of the upstream's
  server key, which an upstream needs. The lines are checked by their
  rules and do nothing else yet (#4421).
