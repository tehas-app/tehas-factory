;; A component of the world that also exports an interface the world does
;; not name (src/adapter_component.rs). The world's two exports stand beside
;; the extra one, so the refusal is the export it adds.
(component
  (import "tehas:adapter/outcome@3.0.0" (instance))
  (import "tehas:adapter/http@3.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (instance $site)
  (export "tehas:adapter/site@3.0.0" (instance $site))
  (export "tehas:adapter/back-door@3.0.0" (instance $site))
  (instance $credential)
  (export "tehas:adapter/credential@3.0.0" (instance $credential))
)
