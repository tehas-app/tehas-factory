;; A component of the world's imports whose site is an empty instance: the
;; site's name, none of its functions or types (src/adapter_component.rs).
;; The credential export is whole, so the one refusal is the empty site.
(component
  (import "tehas:adapter/outcome@3.0.0" (instance))
  (import "tehas:adapter/http@3.0.0" (instance))
  (import "tehas:adapter/log@3.0.0" (instance))
  (import "tehas:adapter/blobs@3.0.0" (instance))
  (instance $site)
  (export "tehas:adapter/site@3.0.0" (instance $site))
  ;; The credential types, once here and once in the export's own copy, the
  ;; two held equal by the instantiation the export is made of.
  (type $sent (enum "no" "maybe"))
  (type $lost (enum "changed" "gone" "head-moved" "elsewhere"))
  (type $refusal
    (enum "invalid" "cycle" "not-mergeable" "exists" "unsupported"
          "read-only" "unknown"))
  (type $pool (enum "calls" "priced" "search" "writes" "unknown"))
  (type $at s64)
  (type $outcome-spent (record (field "pool" $pool) (field "until" $at)))
  (type $passing (enum "timeout" "unreachable" "server" "broken"))
  (type $outcome-unavailable
    (record (field "why" $passing) (field "sent" $sent)))
  (type $unread (enum "cut" "inconsistent" "too-large" "malformed" "unknown"))
  (type $outcome
    (variant
      (case "not-found")
      (case "conflict" $lost)
      (case "refused" $refusal)
      (case "forbidden")
      (case "signed-out")
      (case "spent" $outcome-spent)
      (case "unavailable" $outcome-unavailable)
      (case "unread" $unread)))
  (type $login string)
  (type $app-facts
    (record
      (field "grants" (list (tuple string string)))
      (field "on" (list $login))
      (field "here" bool)))
  (type $r-app (result $app-facts (error $outcome)))
  (type $r-bool (result bool (error $outcome)))
  (type $r-none (result (error $outcome)))
  (type $ft-app (func (result $r-app)))
  (type $ft-bool (func (result $r-bool)))
  (type $ft-none (func (result $r-none)))
  ;; The five answers, each a stub returning its discriminant from one page
  ;; of memory, lifted as the host's door lifts them.
  (core module $stub
    (memory (export "mem") 1)
    (func (export "app") (result i32) (i32.const 0))
    (func (export "is-group") (result i32) (i32.const 0))
    (func (export "mint") (result i32) (i32.const 0))
    (func (export "signed-in") (result i32) (i32.const 0))
    (func (export "app-made") (result i32) (i32.const 0))
  )
  (core instance $ci (instantiate $stub))
  (func $app (type $ft-app)
    (canon lift (core func $ci "app") (memory (core memory $ci "mem"))))
  (func $is-group (type $ft-bool)
    (canon lift (core func $ci "is-group") (memory (core memory $ci "mem"))))
  (func $mint (type $ft-none)
    (canon lift (core func $ci "mint") (memory (core memory $ci "mem"))))
  (func $signed-in (type $ft-none)
    (canon lift (core func $ci "signed-in") (memory (core memory $ci "mem"))))
  (func $app-made (type $ft-none)
    (canon lift (core func $ci "app-made") (memory (core memory $ci "mem"))))
  (component $credential-impl
    (type $sent (enum "no" "maybe"))
    (type $lost (enum "changed" "gone" "head-moved" "elsewhere"))
    (type $refusal
      (enum "invalid" "cycle" "not-mergeable" "exists" "unsupported"
            "read-only" "unknown"))
    (type $pool (enum "calls" "priced" "search" "writes" "unknown"))
    (type $at s64)
    (type $outcome-spent (record (field "pool" $pool) (field "until" $at)))
    (type $passing (enum "timeout" "unreachable" "server" "broken"))
    (type $outcome-unavailable
      (record (field "why" $passing) (field "sent" $sent)))
    (type $unread
      (enum "cut" "inconsistent" "too-large" "malformed" "unknown"))
    (type $outcome
      (variant
        (case "not-found")
        (case "conflict" $lost)
        (case "refused" $refusal)
        (case "forbidden")
        (case "signed-out")
        (case "spent" $outcome-spent)
        (case "unavailable" $outcome-unavailable)
        (case "unread" $unread)))
    (type $login string)
    (type $app-facts
      (record
        (field "grants" (list (tuple string string)))
        (field "on" (list $login))
        (field "here" bool)))
    (type $r-app (result $app-facts (error $outcome)))
    (type $r-bool (result bool (error $outcome)))
    (type $r-none (result (error $outcome)))
    (type $ft-app (func (result $r-app)))
    (type $ft-bool (func (result $r-bool)))
    (type $ft-none (func (result $r-none)))
    (import "import-func-app" (func $imp-app (type $ft-app)))
    (import "import-func-is-group" (func $imp-is-group (type $ft-bool)))
    (import "import-func-mint" (func $imp-mint (type $ft-none)))
    (import "import-func-signed-in" (func $imp-signed-in (type $ft-none)))
    (import "import-func-app-made" (func $imp-app-made (type $ft-none)))
    (export "app" (func $imp-app))
    (export "is-group" (func $imp-is-group))
    (export "mint" (func $imp-mint))
    (export "signed-in" (func $imp-signed-in))
    (export "app-made" (func $imp-app-made))
    (export "login" (type $login))
    (export "outcome" (type $outcome))
    (export "app-facts" (type $app-facts))
  )
  (instance $credential (instantiate $credential-impl
    (with "import-func-app" (func $app))
    (with "import-func-is-group" (func $is-group))
    (with "import-func-mint" (func $mint))
    (with "import-func-signed-in" (func $signed-in))
    (with "import-func-app-made" (func $app-made))
  ))
  (export "tehas:adapter/credential@3.0.0" (instance $credential))
)
