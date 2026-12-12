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
    (export "read" (func (param "path" string) (result (result (list u8) (error $e)))))
    (export "write" (func (param "path" string) (param "data" (list u8))
      (result (result (error $e)))))))
  (import "tehas:plugin/git@2.0.0" (instance $git
    (alias outer 1 $error (type $e1))
    (export "error" (type $e (eq $e1)))
    (export "head" (func (result (result string (error $e)))))))
  (core module $Libc
    (memory (export "memory") 4)
    (data (i32.const 65536) "{\"api\":1,\"answer\":\"allow\"}")
    (data (i32.const 65600) "the run found what an earlier run left")
    (data (i32.const 65700) "/out/seen.txt")
    (data (i32.const 65720) "/work/scratch.txt")
    (data (i32.const 65740) "/state/kept.txt")
    (data (i32.const 65760) "/state/saw.txt")
    (data (i32.const 65780) "one")
    (data (i32.const 65790) "two")
    (data (i32.const 65800) "yes")
    (data (i32.const 65810) "first")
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

  (core func $fs.read (canon lower (func $fs "read") (memory $mem) (realloc $realloc)))
  (core func $fs.write (canon lower (func $fs "write") (memory $mem) (realloc $realloc)))
  (core func $git.head (canon lower (func $git "head") (memory $mem) (realloc $realloc)))

  (core module $Probe
    (import "host" "memory" (memory 1))
    (import "host" "fs.read" (func $fs.read (param i32 i32 i32)))
    (import "host" "fs.write" (func $fs.write (param i32 i32 i32 i32 i32)))
    (import "host" "git.head" (func $git.head (param i32)))
    (func (export "driver-run") (param $p i32) (param $l i32) (result i32)
      ;; An earlier run's out file standing here means the set was not
      ;; made fresh: answer the driver's own error and the law sees it.
      (call $fs.read (i32.const 65700) (i32.const 13) (i32.const 40))
      (if (i32.eq (i32.load (i32.const 40)) (i32.const 0))
        (then
          (i32.store (i32.const 16) (i32.const 1))
          (i32.store (i32.const 20) (i32.const 65600))
          (i32.store (i32.const 24) (i32.const 38))
          (return (i32.const 16))))
      (call $fs.write (i32.const 65700) (i32.const 13)
        (i32.const 65780) (i32.const 3) (i32.const 40))
      (call $fs.write (i32.const 65720) (i32.const 17)
        (i32.const 65790) (i32.const 3) (i32.const 40))
      ;; Kept files: a run that finds them marks that it did, and a run
      ;; that finds none leaves the first mark for the next one.
      (call $fs.read (i32.const 65740) (i32.const 15) (i32.const 44))
      (if (i32.eq (i32.load (i32.const 44)) (i32.const 0))
        (then
          (call $fs.write (i32.const 65760) (i32.const 14)
            (i32.const 65800) (i32.const 3) (i32.const 40)))
        (else
          (call $fs.write (i32.const 65740) (i32.const 15)
            (i32.const 65810) (i32.const 5) (i32.const 40))))
      ;; The head call: the law holds the run here to read its places.
      (call $git.head (i32.const 48))
      (loop $l (br $l))
      (i32.store (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (i32.const 65536))
      (i32.store (i32.const 24) (i32.const 26))
      (i32.const 16)))
  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "fs.read" (func $fs.read))
      (export "fs.write" (func $fs.write))
      (export "git.head" (func $git.head))))))

  (func $x.run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $probe "driver-run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $x.run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
