### Changes

- A plugin that needs a plugin this host keeps off is no longer refused by
  `tehas update` with "needs `x`, which is not in TEHAS_PLUGINS". The plugin
  is named in TEHAS_PLUGINS, so the refusal now names it as off: "needs `x`,
  which is off" (tehas-app/tehas-factory#4439).
