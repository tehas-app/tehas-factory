;; A component that imports no tehas:adapter/http@3.1.0: it could not reach
;; its site (src/adapter_component.rs). Both of the world's exports stand,
;; so the refusal is the import it misses.
(component
  (import "tehas:adapter/outcome@3.1.0" (instance))
  (import "tehas:adapter/log@3.1.0" (instance (export "log" (func (param "line" string)))))
  (instance $site)
  (export "tehas:adapter/site@3.1.0" (instance $site))
  (instance $credential)
  (export "tehas:adapter/credential@3.1.0" (instance $credential))
)
