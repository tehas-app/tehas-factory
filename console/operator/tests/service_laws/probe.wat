;; The door probe: one component that imports every port the door links,
;; `fs.read`, `log.log`, `git.head`, `model.chat`, `wasm.load` and
;; `run.module`, exports each again so a law reaches them the way a plugin
;; does, through the canonical ABI, and exports the driver: `run` of
;; tehas:plugin/driver@2.0.0 answers the one gate allow this repository's
;; schema gives, so the door's own path (tests/it/service_laws.rs) runs a
;; whole ask of it. `after` answers 7: a run that calls it proves the run
;; went on after its host calls.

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

  (import "tehas:plugin/log@2.0.0" (instance $log
    (export "log" (func (param "line" string)))))

  (import "tehas:plugin/git@2.0.0" (instance $git
    (alias outer 1 $error (type $e1))
    (export "error" (type $e (eq $e1)))
    (export "head" (func (result (result string (error $e)))))))

  (import "tehas:plugin/model@2.0.0" (instance $model
    (alias outer 1 $error (type $e2))
    (export "error" (type $e (eq $e2)))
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

  (import "tehas:plugin/run@2.0.0" (instance $run
    (alias outer 1 $error (type $e3))
    (export "error" (type $e (eq $e3)))
    (type $exit0 (record (field "stdout" string) (field "code" s32)))
    (export "exit" (type $exit (eq $exit0)))
    (export "module" (func (param "path" string) (param "argv" (list string))
      (param "env" (list (tuple string string)))
      (result (result $exit (error $e)))))))
  (alias export $run "exit" (type $exit))

  ;; `load` would hand out a module handle; the door's standing-in row
  ;; never does, and a handle is a number, so the probe asks for one and
  ;; reads the refusal.
  ;; The handle is the resource the rows hand out, not a plain number:
  ;; `wasm.load` answers an owned module or the error.
  (import "tehas:plugin/wasm@2.0.0" (instance $wasm
    (alias outer 1 $error (type $e4))
    (export "error" (type $e (eq $e4)))
    (export "module" (type $module (sub resource)))
    (export "load" (func (param "name" string) (result (result (own $module) (error $e)))))))

  ;; The memory, and a bump allocator that never frees: a probe lives for
  ;; one law. The data holds the gate answer the driver returns, kept at
  ;; the top of the first page where the bump cannot reach it.
  (core module $Libc
    (memory (export "memory") 1)
    (data (i32.const 65000) "{\"api\":1,\"answer\":\"allow\"}")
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
  (core func $log.log (canon lower (func $log "log") (memory $mem) (realloc $realloc)))
  (core func $git.head (canon lower (func $git "head") (memory $mem) (realloc $realloc)))
  (core func $model.chat (canon lower (func $model "chat") (memory $mem) (realloc $realloc)))
  (core func $run.module (canon lower (func $run "module") (memory $mem) (realloc $realloc)))
  (core func $wasm.load (canon lower (func $wasm "load") (memory $mem) (realloc $realloc)))

  ;; Each export hands its flat arguments to the import with the answer's
  ;; place, 16, and answers that place. One call at a time reads it.
  (core module $Probe
    (import "host" "memory" (memory 1))
    (import "host" "fs.read" (func $fs.read (param i32 i32 i32)))
    (import "host" "log.log" (func $log.log (param i32 i32)))
    (import "host" "git.head" (func $git.head (param i32)))
    (import "host" "model.chat" (func $model.chat (param i32 i32 i32 i32)))
    (import "host" "run.module" (func $run.module (param i32 i32 i32 i32 i32 i32 i32)))
    (import "host" "wasm.load" (func $wasm.load (param i32 i32 i32)))

    (func (export "fs-read") (param i32 i32) (result i32)
      (call $fs.read (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "log-log") (param i32 i32)
      (call $log.log (local.get 0) (local.get 1)))
    (func (export "git-head") (result i32)
      (call $git.head (i32.const 16)) (i32.const 16))
    (func (export "model-chat") (param i32 i32 i32) (result i32)
      (call $model.chat (local.get 0) (local.get 1) (local.get 2) (i32.const 16))
      (i32.const 16))
    (func (export "run-module") (param i32 i32 i32 i32 i32 i32) (result i32)
      (call $run.module
        (local.get 0) (local.get 1) (local.get 2) (local.get 3)
        (local.get 4) (local.get 5) (i32.const 16))
      (i32.const 16))
    (func (export "wasm-load") (param i32 i32) (result i32)
      (call $wasm.load (local.get 0) (local.get 1) (i32.const 16)) (i32.const 16))
    (func (export "after") (result i32) (i32.const 7))

    ;; The driver's `run`, in the probe's own memory: it asks `git.head`
    ;; first, so a law can hold the run inside that one host call, then
    ;; writes the gate allow as its answer, the case at 16 and the text's
    ;; place and length at 20 and 24, and answers that place. The head
    ;; answer is read at 32; the text is the data at 65000. It ignores
    ;; what `git.head` answers and reads nothing of the ctx.
    (func (export "driver-run") (param i32 i32) (result i32)
      (call $git.head (i32.const 32))
      (i32.store (i32.const 16) (i32.const 0))
      (i32.store (i32.const 20) (i32.const 65000))
      (i32.store (i32.const 24) (i32.const 26))
      (i32.const 16)))

  (core instance $probe (instantiate $Probe
    (with "host" (instance
      (export "memory" (memory $mem))
      (export "fs.read" (func $fs.read))
      (export "log.log" (func $log.log))
      (export "git.head" (func $git.head))
      (export "model.chat" (func $model.chat))
      (export "run.module" (func $run.module))
      (export "wasm.load" (func $wasm.load))))))

  (func $x.fs-read (param "path" string) (result (result (list u8) (error $error)))
    (canon lift (core func $probe "fs-read") (memory $mem) (realloc $realloc)))
  (func $x.log-log (param "line" string)
    (canon lift (core func $probe "log-log") (memory $mem) (realloc $realloc)))
  (func $x.git-head (result (result string (error $error)))
    (canon lift (core func $probe "git-head") (memory $mem) (realloc $realloc)))
  (func $x.model-chat (param "req" $request) (result (result $answer (error $error)))
    (canon lift (core func $probe "model-chat") (memory $mem) (realloc $realloc)))
  (func $x.run-module (param "path" string) (param "argv" (list string))
    (param "env" (list (tuple string string)))
    (result (result $exit (error $error)))
    (canon lift (core func $probe "run-module") (memory $mem) (realloc $realloc)))
  (func $x.wasm-load (param "name" string) (result (result u32 (error $error)))
    (canon lift (core func $probe "wasm-load") (memory $mem) (realloc $realloc)))
  (func $x.after (result s32) (canon lift (core func $probe "after")))

  (export "fs-read" (func $x.fs-read))
  (export "log-log" (func $x.log-log))
  (export "git-head" (func $x.git-head))
  (export "model-chat" (func $x.model-chat))
  (export "run-module" (func $x.run-module))
  (export "wasm-load" (func $x.wasm-load))
  (export "after" (func $x.after))

  ;; The driver, lifted from the probe's own `driver-run`.
  (func $x.run (param "ctx" string) (result (result string (error $error)))
    (canon lift (core func $probe "driver-run") (memory $mem) (realloc $realloc)))
  (instance $face (export "run" (func $x.run)))
  (export "tehas:plugin/driver@2.0.0" (instance $face)))
