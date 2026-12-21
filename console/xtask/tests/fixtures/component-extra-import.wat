;; A component of the world that also imports an interface the world does
;; not import, the ledger of a later minor (src/adapter_component.rs). Both of
;; the world's exports stand, so the refusal is the import it adds.
(component
  (import "tehas:adapter/outcome@3.0.0" (instance))
  (import "tehas:adapter/http@3.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (import "tehas:adapter/ledger@3.0.0" (instance (export "spend" (func (param "pool" string) (result string)))))
  (instance $site)
  (export "tehas:adapter/site@3.0.0" (instance $site))
  (instance $credential)
  (export "tehas:adapter/credential@3.0.0" (instance $credential))
)
