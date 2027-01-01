;; A plugin's test of the world plugin-test (tests/it/cases.rs): it exports
;; `run` of tehas:plugin/tests@2.0.0. With no filter it answers three
;; cases: `passes`, `fails` (why: "it failed") and `reads-the-fake`, which
;; puts /product/a on the fake and reads it back through fs.read, so it
;; passes only when the run is granted product (why: "unread"). With a
;; filter it answers one passing case named as the filter it was given.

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

  (import "tehas:plugin/fs@2.0.0" (instance $fs
    (alias outer 1 $error (type $e0))
    (export "error" (type $e (eq $e0)))
    (export "read" (func (param "path" string) (result (result (list u8) (error $e)))))))

  (import "tehas:plugin/fake@2.0.0" (instance $fake
    (alias outer 1 $error (type $e0))
    (export "error" (type $e (eq $e0)))
    (export "file" (func (param "path" string) (param "data" (list u8))
      (result (result (error $e)))))))

  (core module $Libc
    (memory (export "memory") 1)
    (data (i32.const 100) "passes")
    (data (i32.const 110) "fails")
    (data (i32.const 120) "it failed")
    (data (i32.const 140) "reads-the-fake")
    (data (i32.const 160) "/product/a")
    (data (i32.const 180) "x")
    (data (i32.const 190) "unread")
    (global $next (mut i32) (i32.const 4096))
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

  (core func $fs.read (canon lower (func $fs "read") (memory $mem) (realloc $realloc)))
  (core func $fake.file (canon lower (func $fake "file") (memory $mem) (realloc $realloc)))

  ;; A case is 20 bytes: the name's place and length, then the failure's
  ;; case byte at 8 and its text's place and length at 12 and 16. The
  ;; cases are at 512, and the list's place and length at 400.
  (core module $Tests
    (import "libc" "memory" (memory 1))
    (import "host" "read" (func $read (param i32 i32 i32)))
    (import "host" "file" (func $file (param i32 i32 i32 i32 i32)))
    (func $case (param $at i32) (param $name i32) (param $len i32)
      (param $failed i32) (param $why i32) (param $why_len i32)
      (i32.store (local.get $at) (local.get $name))
      (i32.store offset=4 (local.get $at) (local.get $len))
      (i32.store8 offset=8 (local.get $at) (local.get $failed))
      (i32.store offset=12 (local.get $at) (local.get $why))
      (i32.store offset=16 (local.get $at) (local.get $why_len)))
    (func (export "run") (param $some i32) (param $at i32) (param $len i32) (result i32)
      (if (local.get $some)
        (then
          (call $case (i32.const 512) (local.get $at) (local.get $len)
            (i32.const 0) (i32.const 0) (i32.const 0))
          (i32.store (i32.const 400) (i32.const 512))
          (i32.store (i32.const 404) (i32.const 1))
          (return (i32.const 400))))
      (call $case (i32.const 512) (i32.const 100) (i32.const 6)
        (i32.const 0) (i32.const 0) (i32.const 0))
      (call $case (i32.const 532) (i32.const 110) (i32.const 5)
        (i32.const 1) (i32.const 120) (i32.const 9))
      (call $file (i32.const 160) (i32.const 10) (i32.const 180) (i32.const 1) (i32.const 32))
      (call $read (i32.const 160) (i32.const 10) (i32.const 48))
      (call $case (i32.const 552) (i32.const 140) (i32.const 14)
        (i32.load8_u (i32.const 48)) (i32.const 190) (i32.const 6))
      (i32.store (i32.const 400) (i32.const 512))
      (i32.store (i32.const 404) (i32.const 3))
      (i32.const 400)))
  (core instance $tests (instantiate $Tests
    (with "libc" (instance $libc))
    (with "host" (instance
      (export "read" (func $fs.read))
      (export "file" (func $fake.file))))))

  (type $case (record (field "name" string) (field "failure" (option string))))
  (func $run (param "filter" (option string)) (result (list $case))
    (canon lift (core func $tests "run") (memory $mem) (realloc $realloc)))
  (instance $face (export "case" (type $case)) (export "run" (func $run)))
  (export "tehas:plugin/tests@2.0.0" (instance $face)))
