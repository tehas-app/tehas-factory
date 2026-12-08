### Changes

- The second weighing of needs now holds a plugin the host keeps off by its
  enablement record, weighed off, instead of leaving it out of the weighing.
  Where needs are read, a dependant of such a plugin is refused as off:
  "needs `x`, which is off", not as missing: "needs `x`, which is not in
  TEHAS_PLUGINS". A manifest read today refuses the needs key, so no host
  reaches that wording through `tehas update` yet; the change is the
  groundwork its next reader will use, proved by a test that puts the need
  on the weighing by hand. The resolver alone words the refusal (#4439).
