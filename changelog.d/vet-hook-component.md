### Changes

- A plugin's gate hook can now be a compiled WebAssembly component. The
  gate's door has always run one, but vetting refused it, so no hook of
  this kind could be installed. Vetting now accepts it. A gate hook
  written in JavaScript works as it did, and so does every other module
  of a plugin.
- The gate hook's component is now read up to 32 MiB, the size the door
  already takes for a component (`TEHAS_PLUGIN_COMPONENT_MAX` by
  default). A 12 MB hook built by componentize-js can reach the door.
  The plugin's other modules, a view's module and an adapter's
  component keep the 8 MiB cap they had before, and so does every
  module that is not the gate hook's entry.
