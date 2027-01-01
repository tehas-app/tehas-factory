;; Calls host functions of the world through the operator's imports
;; (tests/it/limits.rs): `wait` answers `git.head`'s result with its named
;; error, `hold` calls `git.default-branch`, which the tests make block
;; until they let it go, and `log` writes one line through `log.log`, which
;; answers nothing. `after` shows the run goes on after a call.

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

  (import "tehas:plugin/git@2.0.0" (instance $git
    (alias outer 1 $error (type $e0))
    (export "error" (type $e (eq $e0)))
    (export "head" (func (result (result string (error $e)))))
    (export "default-branch" (func (result (result string (error $e)))))))

  (import "tehas:plugin/log@2.0.0" (instance $log
    (export "log" (func (param "line" string)))))

  ;; The memory, and a bump allocator that never frees: a run is short.
  (core module $Libc
    (memory (export "memory") 1)
    (data (i32.const 512) "a line")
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

  (core func $head (canon lower (func $git "head") (memory $mem) (realloc $realloc)))
  (core func $branch
    (canon lower (func $git "default-branch") (memory $mem) (realloc $realloc)))
  (core func $line (canon lower (func $log "log") (memory $mem)))

  (core module $Stub
    (import "host" "head" (func $head (param i32)))
    (import "host" "branch" (func $branch (param i32)))
    (import "host" "log" (func $log (param i32 i32)))
    (func (export "wait") (result i32)
      (call $head (i32.const 16)) (i32.const 16))
    (func (export "hold") (call $branch (i32.const 32)))
    (func (export "log") (call $log (i32.const 512) (i32.const 6)))
    (func (export "after") (result i32) (i32.const 7)))
  (core instance $stub (instantiate $Stub
    (with "host" (instance
      (export "head" (func $head))
      (export "branch" (func $branch))
      (export "log" (func $line))))))

  (func (export "wait") (result (result string (error $error)))
    (canon lift (core func $stub "wait") (memory $mem)))
  (func (export "hold") (canon lift (core func $stub "hold")))
  (func (export "log") (canon lift (core func $stub "log")))
  (func (export "after") (result s32) (canon lift (core func $stub "after"))))
