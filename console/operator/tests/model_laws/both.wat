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
    (export "head" (func (result (result string (error $e)))))))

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
  (alias export $model "chat-request" (type $request))
  (alias export $model "chat-answer" (type $answer))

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

  (core func $git.head (canon lower (func $git "head") (memory $mem) (realloc $realloc)))
  (core func $model.chat (canon lower (func $model "chat") (memory $mem) (realloc $realloc)))

  ;; Each export hands its flat arguments to the import with the answer's
  ;; place, 16, and answers that place.
  (core module $Probe
    (import "host" "git.head" (func $git.head (param i32)))
    (import "host" "model.chat" (func $model.chat (param i32 i32 i32 i32)))
    (func (export "git-head") (result i32)
      (call $git.head (i32.const 16)) (i32.const 16))
    (func (export "model-chat") (param i32 i32 i32) (result i32)
      (call $model.chat (local.get 0) (local.get 1) (local.get 2) (i32.const 16))
      (i32.const 16))
    (func (export "after") (result i32) (i32.const 7)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance (export "git.head" (func $git.head))
                           (export "model.chat" (func $model.chat))))))

  (func $x.git-head (result (result string (error $error)))
    (canon lift (core func $probe "git-head") (memory $mem) (realloc $realloc)))
  (func $x.model-chat (param "req" $request) (result (result $answer (error $error)))
    (canon lift (core func $probe "model-chat") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "git-head" (func $x.git-head))
  (export "model-chat" (func $x.model-chat))
  (export "after" (func $x.after)))
