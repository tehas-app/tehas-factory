;; The fs probe: a component that imports `fs` and `log` of the world
;; tehas:plugin@2.0.0 and exports each again, so a law calls a host
;; function the way a plugin does, through the canonical ABI, into the
;; operator's link of it (tests/it/fs_laws.rs). `after` answers 7: a run that
;; calls it proves the run went on after its host calls.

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
    (type $kind0 (enum "file" "dir" "other"))
    (export "kind" (type $kind (eq $kind0)))
    (type $entry0 (record (field "path" string) (field "kind" $kind)))
    (export "entry" (type $entry (eq $entry0)))
    (type $stat0 (record (field "kind" $kind) (field "size" f64) (field "mtime-ms" f64)))
    (export "file-stat" (type $stat (eq $stat0)))
    (export "read" (func (param "path" string) (result (result (list u8) (error $e)))))
    (export "list" (func (param "path" string) (param "recursive" bool)
      (result (result (list $entry) (error $e)))))
    (export "stat" (func (param "path" string) (result (result $stat (error $e)))))
    (export "write" (func (param "path" string) (param "data" (list u8))
      (result (result (error $e)))))
    (export "remove" (func (param "path" string) (result (result (error $e)))))))
  (alias export $fs "entry" (type $entry))
  (alias export $fs "file-stat" (type $stat))

  (import "tehas:plugin/log@2.0.0" (instance $log
    (export "log" (func (param "line" string)))))

  ;; The memory, and a bump allocator that never frees: a probe lives for
  ;; one law.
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

  (core func $fs.read (canon lower (func $fs "read") (memory $mem) (realloc $realloc)))
  (core func $fs.list (canon lower (func $fs "list") (memory $mem) (realloc $realloc)))
  (core func $fs.stat (canon lower (func $fs "stat") (memory $mem) (realloc $realloc)))
  (core func $fs.write (canon lower (func $fs "write") (memory $mem) (realloc $realloc)))
  (core func $fs.remove (canon lower (func $fs "remove") (memory $mem) (realloc $realloc)))
  (core func $log.log (canon lower (func $log "log") (memory $mem)))

  ;; Each export hands its flat arguments to the import with the answer's
  ;; place, 16, and answers that place. One call at a time reads it.
  (core module $Probe
    (import "host" "fs.read" (func $fs.read (param i32 i32 i32)))
    (import "host" "fs.list" (func $fs.list (param i32 i32 i32 i32)))
    (import "host" "fs.stat" (func $fs.stat (param i32 i32 i32)))
    (import "host" "fs.write" (func $fs.write (param i32 i32 i32 i32 i32)))
    (import "host" "fs.remove" (func $fs.remove (param i32 i32 i32)))
    (import "host" "log.log" (func $log.log (param i32 i32)))

    (func (export "fs-read") (param i32 i32) (result i32)
      (call $fs.read (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "fs-list") (param i32 i32 i32) (result i32)
      (call $fs.list (local.get 0) (local.get 1) (local.get 2) (i32.const 16))
      (i32.const 16))
    (func (export "fs-stat") (param i32 i32) (result i32)
      (call $fs.stat (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "fs-write") (param i32 i32 i32 i32) (result i32)
      (call $fs.write (local.get 0) (local.get 1) (local.get 2) (local.get 3) (i32.const 16))
      (i32.const 16))
    (func (export "fs-remove") (param i32 i32) (result i32)
      (call $fs.remove (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "log-log") (param i32 i32)
      (call $log.log (local.get 0) (local.get 1)))
    (func (export "after") (result i32) (i32.const 7)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "fs.read" (func $fs.read))
      (export "fs.list" (func $fs.list))
      (export "fs.stat" (func $fs.stat))
      (export "fs.write" (func $fs.write))
      (export "fs.remove" (func $fs.remove))
      (export "log.log" (func $log.log))))))

  (func $x.fs-read (param "path" string) (result (result (list u8) (error $error)))
    (canon lift (core func $probe "fs-read") (memory $mem) (realloc $realloc)))
  (func $x.fs-list (param "path" string) (param "recursive" bool)
    (result (result (list $entry) (error $error)))
    (canon lift (core func $probe "fs-list") (memory $mem) (realloc $realloc)))
  (func $x.fs-stat (param "path" string) (result (result $stat (error $error)))
    (canon lift (core func $probe "fs-stat") (memory $mem) (realloc $realloc)))
  (func $x.fs-write (param "path" string) (param "data" (list u8))
    (result (result (error $error)))
    (canon lift (core func $probe "fs-write") (memory $mem) (realloc $realloc)))
  (func $x.fs-remove (param "path" string) (result (result (error $error)))
    (canon lift (core func $probe "fs-remove") (memory $mem) (realloc $realloc)))
  (func $x.log-log (param "line" string)
    (canon lift (core func $probe "log-log") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "fs-read" (func $x.fs-read))
  (export "fs-list" (func $x.fs-list))
  (export "fs-stat" (func $x.fs-stat))
  (export "fs-write" (func $x.fs-write))
  (export "fs-remove" (func $x.fs-remove))
  (export "log-log" (func $x.log-log))
  (export "after" (func $x.after)))
