### Changes

- The plugin engine is pinned in `api/engine/pin`: the release
  engine-componentize-js-0.23.0, the commit it was built from, the sha256
  of its component and of its `.wit`. A law holds the pin's form and that
  the `.wit` the engine check is tested on is the pinned engine's. Nothing
  runs the engine yet (tehas-app/tehas-factory#3301).
