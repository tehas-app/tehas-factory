;; A component of the world's imports whose site is an empty instance: the
;; site's name, none of its functions or types (src/adapter_component.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/http@2.0.0" (instance))
  (import "tehas:adapter/log@2.0.0" (instance))
  (import "tehas:adapter/blobs@2.0.0" (instance))
  (instance $site)
  (export "tehas:adapter/site@2.0.0" (instance $site))
)
