;; A component that imports an interface of the world's package the world
;; does not import yet: the package alone is no warrant (tests/laws/imports.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/http@2.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (import "tehas:adapter/blobs@2.0.0" (instance (export "read" (func (param "file" string) (result string)))))
)
