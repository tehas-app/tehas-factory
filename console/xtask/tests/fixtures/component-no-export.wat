;; A component of the world's imports that exports neither the site nor
;; the credential (src/adapter_component.rs).
(component
  (import "tehas:adapter/outcome@3.1.0" (instance))
  (import "tehas:adapter/http@3.1.0" (instance (export "request" (func (param "req" string) (result u32)))))
)
