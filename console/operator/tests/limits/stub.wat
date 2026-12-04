;; Calls the stub host functions the tests define (tests/limits.rs): `wait`
;; answers the world's result with its named error, `hold` blocks until the
;; test lets it go. `after` shows the run goes on after a call.

(component
  (type $e0 (variant
    (case "not-granted" string)
    (case "refused" string)
    (case "missing" string)
    (case "budget" string)
    (case "too-large" string)
    (case "timeout" string)
    (case "unavailable" string)))
  (import "error" (type $e (eq $e0)))
  (import "wait" (func $wait (result (result (error $e)))))
  (import "hold" (func $hold))

  ;; The memory, and a bump allocator that never frees: a run is short.
  (core module $Libc
    (memory (export "memory") 1)
    (global $next (mut i32) (i32.const 1024))
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $at i32)
      (local.set $at
        (i32.and
          (i32.add (global.get $next) (i32.sub (local.get 2) (i32.const 1)))
          (i32.sub (i32.const 0) (local.get 2))))
      (global.set $next (i32.add (local.get $at) (local.get 3)))
      (local.get $at)))
  (core instance $libc (instantiate $Libc))
  (alias core export $libc "memory" (core memory $mem))
  (alias core export $libc "realloc" (core func $realloc))

  (core func $wait.lower (canon lower (func $wait) (memory $mem) (realloc $realloc)))
  (core func $hold.lower (canon lower (func $hold)))

  (core module $Stub
    (import "host" "wait" (func $wait (param i32)))
    (import "host" "hold" (func $hold))
    (func (export "wait") (result i32)
      (call $wait (i32.const 16)) (i32.const 16))
    (func (export "hold") (call $hold))
    (func (export "after") (result i32) (i32.const 7)))
  (core instance $stub (instantiate $Stub
    (with "host" (instance
      (export "wait" (func $wait.lower))
      (export "hold" (func $hold.lower))))))

  (func (export "wait") (result (result (error $e)))
    (canon lift (core func $stub "wait") (memory $mem)))
  (func (export "hold") (canon lift (core func $stub "hold")))
  (func (export "after") (result s32) (canon lift (core func $stub "after"))))
