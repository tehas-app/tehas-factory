;; A driver that answers its ctx as it was given (tests/it/drive.rs): it
;; exports `run` of tehas:plugin/driver@2.0.0.

(component
  (import "tehas:plugin/types@2.0.0" (instance $types
    (type $e (variant
      (case "not-granted" string)
      (case "refused" string)
      (case "missing" string)
      (case "budget" string)
      (case "too-large" string)
      (case "timeout" string)
      (case "unavailable" string)))
    (export "error" (type (eq $e)))))
  (alias export $types "error" (type $error))

  ;; The memory, a bump allocator that never frees, and `run`: the answer
  ;; is written at 16 as the canonical ABI lays out result<string, error>,
  ;; the case at 16 and the text's place and length at 20 and 24.
  (core module $Driver
    (memory (export "memory") 1)
    (global $next (mut i32) (i32.const 1024))
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $at i32)
      (local.set $at
        (i32.and
          (i32.add (global.get $next) (i32.sub (local.get 2) (i32.const 1)))
          (i32.sub (i32.const 0) (local.get 2))))
      (global.set $next (i32.add (local.get $at) (local.get 3)))
      (local.get $at))
    (func (export "run") (param $at i32) (param $len i32) (result i32)
      (i32.store8 (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (local.get $at))
      (i32.store (i32.const 24) (local.get $len))
      (i32.const 16)))
  (core instance $driver (instantiate $Driver))
  (alias core export $driver "memory" (core memory $mem))
  (alias core export $driver "realloc" (core func $realloc))

  (func $run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $driver "run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
