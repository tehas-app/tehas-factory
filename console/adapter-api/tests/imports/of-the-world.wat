;; A component of the world's imports, each once: the type owner, http and
;; the log (tests/laws/imports.rs).
(component
  (import "tehas:adapter/outcome@2.0.0" (instance))
  (import "tehas:adapter/http@2.0.0" (instance (export "request" (func (param "req" string) (result u32)))))
  (import "tehas:adapter/log@2.0.0" (instance (export "log" (func (param "line" string)))))
)
