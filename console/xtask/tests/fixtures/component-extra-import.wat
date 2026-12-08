;; A component of the world that also imports an interface the world does
;; not import, the ledger of a later minor (src/adapter_component.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/http@2.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (import "tehas:adapter/ledger@2.0.0" (instance (export "spend" (func (param "pool" string) (result string)))))
  (instance $site)
  (export "tehas:adapter/site@2.0.0" (instance $site))
)
