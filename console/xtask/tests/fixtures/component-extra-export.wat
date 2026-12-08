;; A component of the world that also exports an interface the world does
;; not name (src/adapter_component.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/http@2.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (instance $site)
  (export "tehas:adapter/site@2.0.0" (instance $site))
  (export "tehas:adapter/back-door@2.0.0" (instance $site))
)
