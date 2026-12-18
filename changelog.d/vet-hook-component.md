### Changes

- A plugin's gate hook may run a WebAssembly component: the module the
  manifest lists under `wasm` whose path is the entry of the hook at the
  gate's point is now vetted as a component, the kind the gate's door
  compiles and drives. Before, no such hook could be vetted: vetting
  refused a component where only an adapter may hold one, and a core
  module standing at the entry passed vetting only to fail at the gate
  every time. Every other listed module stays a core module, and vetting
  now refuses a core module at the entry where the door refused it
  before.
