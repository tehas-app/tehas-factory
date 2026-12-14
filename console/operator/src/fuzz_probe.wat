;; The standing-in probe: a component that imports `load` of
;; `tehas:plugin/wasm` and `module` of `tehas:plugin/run` of the world
;; tehas:plugin@2.0.0 and exports each again, so the fuzz bodies at the
;; foot of the operator's fuzz module reach the door's standing-in rows the way a plugin
;; does, through the canonical ABI. `load` would hand out a module handle;
;; the standing-in row never does, and a handle is a number, so the probe
;; asks for one and reads the refusal. The two rows stand in until their
;; engines are linked (spec parts 1.1 and 1.2, tehas-app/tehas-factory#3298):
;; every input of either must answer the named refusal, never success.
;; `after` answers 7: a run that calls it proves the run went on after
;; its host calls.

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

  (import "tehas:plugin/run@2.0.0" (instance $run
    (alias outer 1 $error (type $e3))
    (export "error" (type $e (eq $e3)))
    (type $exit0 (record (field "stdout" string) (field "code" s32)))
    (export "exit" (type $exit (eq $exit0)))
    (export "module" (func (param "path" string) (param "argv" (list string))
      (param "env" (list (tuple string string)))
      (result (result $exit (error $e)))))))
  (alias export $run "exit" (type $exit))

  (import "tehas:plugin/wasm@2.0.0" (instance $wasm
    (alias outer 1 $error (type $e4))
    (export "error" (type $e (eq $e4)))
    (export "load" (func (param "name" string) (result (result u32 (error $e)))))))

  ;; The memory, and a bump allocator that never frees: a probe lives for
  ;; one body call.
  (core module $Libc
    (memory (export "memory") 1)
    (global $heap (mut i32) (i32.const 1024))
    (func (export "realloc") (param $old i32) (param $old_size i32) (param $align i32)
      (param $size i32) (result i32)
      (local $at i32) (local $end i32)
      (local.set $at
        (i32.and
          (i32.sub (i32.add (global.get $heap) (local.get $align)) (i32.const 1))
          (i32.sub (i32.const 0) (local.get $align))))
      (local.set $end (i32.add (local.get $at) (local.get $size)))
      (block $room
        (loop $grow
          (br_if $room
            (i32.le_u (local.get $end) (i32.shl (memory.size) (i32.const 16))))
          (if (i32.eq (memory.grow (i32.const 1)) (i32.const -1))
            (then unreachable))
          (br $grow)))
      (global.set $heap (local.get $end))
      (if (local.get $old_size)
        (then
          (memory.copy (local.get $at) (local.get $old)
            (select (local.get $old_size) (local.get $size)
              (i32.lt_u (local.get $old_size) (local.get $size))))))
      (local.get $at)))
  (core instance $libc (instantiate $Libc))
  (alias core export $libc "memory" (core memory $mem))
  (alias core export $libc "realloc" (core func $realloc))

  (core func $run.module (canon lower (func $run "module") (memory $mem) (realloc $realloc)))
  (core func $wasm.load (canon lower (func $wasm "load") (memory $mem) (realloc $realloc)))

  ;; Each export hands its flat arguments to the import with the answer's
  ;; place, 16, and answers that place. One call at a time reads it.
  (core module $Probe
    (import "host" "run.module" (func $run.module (param i32 i32 i32 i32 i32 i32 i32)))
    (import "host" "wasm.load" (func $wasm.load (param i32 i32 i32)))

    (func (export "run-module") (param i32 i32 i32 i32 i32 i32) (result i32)
      (call $run.module
        (local.get 0) (local.get 1) (local.get 2) (local.get 3)
        (local.get 4) (local.get 5) (i32.const 16))
      (i32.const 16))
    (func (export "wasm-load") (param i32 i32) (result i32)
      (call $wasm.load (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "after") (result i32) (i32.const 7)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "run.module" (func $run.module))
      (export "wasm.load" (func $wasm.load))))))

  (func $x.run-module (param "path" string) (param "argv" (list string))
    (param "env" (list (tuple string string)))
    (result (result $exit (error $error)))
    (canon lift (core func $probe "run-module") (memory $mem) (realloc $realloc)))
  (func $x.wasm-load (param "name" string) (result (result u32 (error $error)))
    (canon lift (core func $probe "wasm-load") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "run-module" (func $x.run-module))
  (export "wasm-load" (func $x.wasm-load))
  (export "after" (func $x.after)))
