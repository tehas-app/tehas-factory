;; The sink probe: one component that writes its standard output through
;; the door's own `wasi:io/streams`, so a law can watch what the run does
;; to the host's memory. The shapes are WIT 0.2.12's, read from the
;; guests the other fixture is built from; the door's answers must stand
;; under them. The driver's ctx picks the law: the character at 13 of
;; `{"trigger":"..."}` says which, so the law asks by the ctx alone.
;;   "big":  one write of one byte past what `check-write` answered; the
;;           run answers `err` when the stream refused it and `ok` when
;;           it took the bytes.
;;   "many": two hundred writes of exactly what `check-write` answered,
;;           a buffer of no line ends — twelve mebibytes, many times the
;;           run's total. The law reads the sink: what it holds stays
;;           under its bound, and what it scanned is the bytes it took,
;;           once each; the run answers `ok` whatever the sink left.

(component
  (import "wasi:io/streams@0.2.12" (instance $streams
    (type $code0
      (enum
        "access-denied"
        "would-block"
        "invalid-json"
        "invalid-data"
        "integrity"
        "concurrent-stream-access"
        "implementation-defined"
        "temporary"
        "permanent"
        "bad-descriptor"
        "invalid-flags"
        "not-supported"
        "not-connected"
        "destination-disabled"
        "destination-unreachable"
        "connection-aborted"
        "connection-refused"
        "connection-reset"
        "unknown"))
    (export "error-code" (type $code (eq $code0)))
    (type $se0 (variant (case "last-operation-failed" $code) (case "closed")))
    (export "stream-error" (type $se (eq $se0)))
    (export "output-stream" (type $out (sub resource)))
    (export "[method]output-stream.write"
      (func (param "self" (borrow $out)) (param "contents" (list u8))
        (result (result (error $se)))))))
  (alias export $streams "output-stream" (type $stream))

  (import "wasi:cli/stdout@0.2.12" (instance $stdout
    (alias outer 1 $stream (type $t2))
    (export "get-stdout" (func (result (own $t2))))))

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

  ;; Two pages: the probe's big buffer runs past the first. The bump
  ;; allocator lives above everything the probe laid out by hand; the
  ;; data holds the two answers.
  (core module $Libc
    (memory (export "memory") 2)
    (data (i32.const 65000) "ok")
    (data (i32.const 65010) "err")
    (global $heap (mut i32) (i32.const 66048))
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
      (local.get $at)))
  (core instance $libc (instantiate $Libc))
  (alias core export $libc "memory" (core memory $mem))
  (alias core export $libc "realloc" (core func $realloc))

  (core func $get-stdout (canon lower (func $stdout "get-stdout") (memory $mem) (realloc $realloc)))
  (core func $write (canon lower (func $streams "[method]output-stream.write") (memory $mem) (realloc $realloc)))

  (core module $Probe
    (import "host" "memory" (memory 2))
    (import "host" "get-stdout" (func $get-stdout (result i32)))
    (import "host" "write" (func $write (param i32 i32 i32 i32)))

    ;; The driver's `run`: the trigger's character at 13 of the ctx
    ;; picks the law; the answer's case, place and length stand at 16,
    ;; 20 and 24, and the run answers that place. The stream-error of a
    ;; refused write lands at 16 from the lowered call, read before the
    ;; answer is written there.
    (func (export "driver-run") (param $ptr i32) (param $len i32) (result i32)
      (local $rep i32)
      (local $c i32)
      (local $text i32)
      (local $size i32)
      (local $i i32)
      (local.set $c (i32.load8_u (i32.add (local.get $ptr) (i32.const 12))))
      (local.set $rep (call $get-stdout))
      (if (i32.eq (local.get $c) (i32.const 98))
        (then
          ;; "big": one write of 65537 bytes, one past what
          ;; `check-write` answers. The stream's answer at 16 says
          ;; whether it was taken: `ok` when the case is Ok, `err`
          ;; when it is the stream error.
          (call $write (local.get $rep) (i32.const 2048) (i32.const 65537) (i32.const 16))
          (local.set $text (i32.const 65010))
          (local.set $size (i32.const 3))
          (if (i32.eqz (i32.load8_u (i32.const 16)))
            (then
              (local.set $text (i32.const 65000))
              (local.set $size (i32.const 2)))))
        (else
          ;; "many": two hundred writes of exactly 65536, the whole of
          ;; what `check-write` answered, whatever the sink takes; the
          ;; buffer is the zeros the memory starts with, so no line
          ;; end ever comes.
          (block $done
            (loop $l
              (call $write (local.get $rep) (i32.const 2048) (i32.const 65536) (i32.const 16))
              (local.set $i (i32.add (local.get $i) (i32.const 1)))
              (br_if $done (i32.ge_u (local.get $i) (i32.const 200)))
              (br $l)))
          (local.set $text (i32.const 65000))
          (local.set $size (i32.const 2))))
      (i32.store8 (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (local.get $text))
      (i32.store (i32.const 24) (local.get $size))
      (i32.const 16)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "get-stdout" (func $get-stdout))
      (export "write" (func $write))))))

  (func $x.run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $probe "driver-run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $x.run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
