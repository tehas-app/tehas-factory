;; A component that imports no tehas:adapter/http@2.0.0: it could not reach
;; its site (src/adapter_component.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/log@2.0.0" (instance (export "log" (func (param "line" string)))))
  (instance $site)
  (export "tehas:adapter/site@2.0.0" (instance $site))
)
