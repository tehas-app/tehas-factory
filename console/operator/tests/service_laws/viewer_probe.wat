;; A driver that writes a kept file and asks the model, one token, whatever
;; its ctx says, then answers the allow.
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
    (export "write" (func (param "path" string) (param "data" (list u8))
      (result (result (error $e)))))))
  (import "tehas:plugin/model@2.0.0" (instance $model
    (alias outer 1 $error (type $e1))
    (export "error" (type $e (eq $e1)))
    (type $role0 (enum "system" "user" "assistant"))
    (export "role" (type $role (eq $role0)))
    (type $message0 (record (field "role" $role) (field "content" string)))
    (export "message" (type $message (eq $message0)))
    (type $request0 (record (field "messages" (list $message)) (field "max-tokens" u32)))
    (export "chat-request" (type $request (eq $request0)))
    (type $answer0 (record (field "text" string) (field "tokens" u32)))
    (export "chat-answer" (type $answer (eq $answer0)))
    (export "chat" (func (param "req" $request) (result (result $answer (error $e)))))))
  (core module $Libc
    (memory (export "memory") 4)
    (data (i32.const 65536) "{\"api\":1,\"answer\":\"allow\"}")
    ;; One message of the user: the role, then the place and the length of
    ;; the text.
    (data (i32.const 65600) "\01\00\00\00\f4\00\01\00\03\00\00\00")
    (data (i32.const 65740) "/state/kept.txt")
    (data (i32.const 65780) "one")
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

  (core func $fs.write (canon lower (func $fs "write") (memory $mem) (realloc $realloc)))
  (core func $model.chat (canon lower (func $model "chat") (memory $mem) (realloc $realloc)))

  (core module $Probe
    (import "host" "memory" (memory 1))
    (import "host" "fs.write" (func $fs.write (param i32 i32 i32 i32 i32)))
    (import "host" "model.chat" (func $model.chat (param i32 i32 i32 i32)))
    (func (export "driver-run") (param $p i32) (param $l i32) (result i32)
      ;; Each call may be refused, and the run answers all the same.
      (call $fs.write (i32.const 65740) (i32.const 15)
        (i32.const 65810) (i32.const 5) (i32.const 40))
      (call $model.chat (i32.const 65600) (i32.const 1) (i32.const 1)
        (i32.const 48))
      (i32.store (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (i32.const 65536))
      (i32.store (i32.const 24) (i32.const 26))
      (i32.const 16)))
  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "fs.write" (func $fs.write))
      (export "model.chat" (func $model.chat))))))

  (func $x.run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $probe "driver-run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $x.run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
