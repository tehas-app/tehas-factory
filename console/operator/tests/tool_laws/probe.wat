;; The tool probe: one component that imports `model` of the world the
;; door links, and exports the driver: `run` of
;; tehas:plugin/driver@2.0.0 calls `model.chat` once through the
;; canonical ABI, and answers the run with the model's own text, so a law
;; on the door sees the model's answer ride the door's frames whole to
;; its asker, byte for byte, with nothing added and nothing cut. The
;; request it sends is fixed: one
;; system message of the bytes `law` and a token ask of 50, so the law
;; can name the frame the channel carried. The chat's answer is read
;; from its place, 4096: the case at 4096, the text's place and length
;; at 4100 and 4104. The run's own answer keeps the case at 16 and the
;; text's place and length at 20 and 24, the way the door's probe
;; answers (tests/service_laws/probe.wat). The bump allocator hands out
;; memory from the end of the first page up, so the fixed places below
;; it stand beyond its reach while the host lowers a long answer.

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

  (import "tehas:plugin/model@2.0.0" (instance $model
    (alias outer 1 $error (type $e0))
    (export "error" (type $e (eq $e0)))
    (type $role0 (enum "system" "user" "assistant"))
    (export "role" (type $role (eq $role0)))
    (type $message0 (record (field "role" $role) (field "content" string)))
    (export "message" (type $message (eq $message0)))
    (type $request0 (record (field "messages" (list $message)) (field "max-tokens" u32)))
    (export "chat-request" (type $request (eq $request0)))
    (type $answer0 (record (field "text" string) (field "tokens" u32)))
    (export "chat-answer" (type $answer (eq $answer0)))
    (export "chat" (func (param "req" $request) (result (result $answer (error $e)))))))
  (alias export $model "chat-request" (type $request))
  (alias export $model "chat-answer" (type $answer))

  ;; The memory, and a bump allocator that never frees: a probe lives for
  ;; one law. The heap starts where the first page ends, past the fixed
  ;; places the driver keeps below; a long answer the host lowers grows
  ;; the memory upward from there and reaches none of them.
  (core module $Libc
    (memory (export "memory") 1)
    ;; The request's one message at 4160: its role (system), and its
    ;; text's place and length, the text itself the bytes `law` at 4176.
    (data (i32.const 4160) "\00\00\00\00\50\10\00\00\03\00\00\00")
    (data (i32.const 4176) "law")
    (global $heap (mut i32) (i32.const 65536))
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

  (core func $model.chat (canon lower (func $model "chat") (memory $mem) (realloc $realloc)))

  ;; The driver, in the probe's own memory: it asks `model.chat` with the
  ;; request the data holds (one message at 4160, the ask 50) and its
  ;; answer's place, 4096; a call the host refused traps the run, since
  ;; no law asks this probe one the door would refuse. Then it answers
  ;; the run with the model's text whole: its own answer's place is 16,
  ;; the case Ok there and the text's place and length read from the
  ;; chat's place. The run reads none of the ctx.
  (core module $Probe
    (import "host" "memory" (memory 1))
    (import "host" "model.chat" (func $model.chat (param i32 i32 i32 i32)))

    (func (export "driver-run") (param $ctx i32) (param $ctx_len i32) (result i32)
      (call $model.chat (i32.const 4160) (i32.const 1) (i32.const 50) (i32.const 4096))
      (if (i32.ne (i32.load (i32.const 4096)) (i32.const 0))
        (then unreachable))
      (i32.store (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (i32.load (i32.const 4100)))
      (i32.store (i32.const 24) (i32.load (i32.const 4104)))
      (i32.const 16)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "model.chat" (func $model.chat))))))

  (func $x.run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $probe "driver-run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $x.run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
