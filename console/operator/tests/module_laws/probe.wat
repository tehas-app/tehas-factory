;; The module laws probe: a component that imports `load` and the methods
;; of `tehas:plugin/wasm` and `module` of `tehas:plugin/run` of the world
;; tehas:plugin@2.0.0 and exports each again, so the laws of
;; `tests/it/module_laws.rs` reach the operator's real rows the way a plugin
;; does, through the canonical ABI. Each export answers its row's own
;; result. A loaded handle is kept in `$h` by `load`, so the method
;; exports follow the load that answered it; the handle is one the rows
;; handed out, which no guest number can imitate. The result area stands
;; at 16, one call in flight at a time, as the fuzz probe's does.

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
    (export "module" (type $module (sub resource)))
    (export "load" (func (param "name" string)
      (result (result (own $module) (error $e)))))
    (export "[method]module.call" (func (param "self" (borrow $module))
      (param "name" string) (param "args" (list f64))
      (result (result (list f64) (error $e)))))
    (export "[method]module.copy-in" (func (param "self" (borrow $module))
      (param "offset" u32) (param "bytes" (list u8))
      (result (result (error $e)))))
    (export "[method]module.copy-out" (func (param "self" (borrow $module))
      (param "offset" u32) (param "len" u32)
      (result (result (list u8) (error $e)))))))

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

  (core func $load (canon lower (func $wasm "load") (memory $mem) (realloc $realloc)))
  (core func $call (canon lower (func $wasm "[method]module.call") (memory $mem) (realloc $realloc)))
  (core func $copy-in
    (canon lower (func $wasm "[method]module.copy-in") (memory $mem) (realloc $realloc)))
  (core func $copy-out
    (canon lower (func $wasm "[method]module.copy-out") (memory $mem) (realloc $realloc)))
  (core func $run (canon lower (func $run "module") (memory $mem) (realloc $realloc)))

  ;; Each export hands its flat arguments to its row with the result area,
  ;; 16, and answers that area. `load` keeps the handle the row answered,
  ;; the area's word after the case, while the case is ok.
  (core module $Probe
    (import "host" "memory" (memory 1))
    (import "host" "load" (func $load (param i32 i32 i32)))
    (import "host" "call" (func $call (param i32 i32 i32 i32 i32 i32)))
    (import "host" "copy-in" (func $copyin (param i32 i32 i32 i32 i32)))
    (import "host" "copy-out" (func $copyout (param i32 i32 i32 i32)))
    (import "host" "run" (func $runm (param i32 i32 i32 i32 i32 i32 i32)))
    (global $h (mut i32) (i32.const -1))

    (func (export "load") (param $p i32) (param $n i32) (result i32)
      (call $load (local.get $p) (local.get $n) (i32.const 16))
      (if (i32.eqz (i32.load (i32.const 16)))
        (then (global.set $h (i32.load (i32.const 20)))))
      (i32.const 16))
    (func (export "call") (param $p i32) (param $n i32) (param $a i32) (param $m i32)
      (result i32)
      (call $call
        (global.get $h) (local.get $p) (local.get $n) (local.get $a) (local.get $m)
        (i32.const 16))
      (i32.const 16))
    (func (export "copy-in") (param $o i32) (param $p i32) (param $n i32) (result i32)
      (call $copyin
        (global.get $h) (local.get $o) (local.get $p) (local.get $n) (i32.const 16))
      (i32.const 16))
    (func (export "copy-out") (param $o i32) (param $l i32) (result i32)
      (call $copyout
        (global.get $h) (local.get $o) (local.get $l) (i32.const 16))
      (i32.const 16))
    (func (export "run-module") (param $p i32) (param $n i32) (param $a i32) (param $m i32)
      (param $e i32) (param $v i32) (result i32)
      (call $runm
        (local.get $p) (local.get $n) (local.get $a) (local.get $m)
        (local.get $e) (local.get $v) (i32.const 16))
      (i32.const 16))
    (func (export "after") (result i32) (i32.const 7)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "load" (func $load))
      (export "call" (func $call))
      (export "copy-in" (func $copy-in))
      (export "copy-out" (func $copy-out))
      (export "run" (func $run))))))

  (func $x.load (param "name" string) (result (result (error $error)))
    (canon lift (core func $probe "load") (memory $mem) (realloc $realloc)))
  (func $x.call (param "name" string) (param "args" (list f64))
    (result (result (list f64) (error $error)))
    (canon lift (core func $probe "call") (memory $mem) (realloc $realloc)))
  (func $x.copy-in (param "offset" u32) (param "bytes" (list u8))
    (result (result (error $error)))
    (canon lift (core func $probe "copy-in") (memory $mem) (realloc $realloc)))
  (func $x.copy-out (param "offset" u32) (param "len" u32)
    (result (result (list u8) (error $error)))
    (canon lift (core func $probe "copy-out") (memory $mem) (realloc $realloc)))
  (func $x.run-module (param "path" string) (param "argv" (list string))
    (param "env" (list (tuple string string)))
    (result (result $exit (error $error)))
    (canon lift (core func $probe "run-module") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "load" (func $x.load))
  (export "call" (func $x.call))
  (export "copy-in" (func $x.copy-in))
  (export "copy-out" (func $x.copy-out))
  (export "run-module" (func $x.run-module))
  (export "after" (func $x.after)))
