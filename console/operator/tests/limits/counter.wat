;; A counter in a global: what one run leaves in its instance, the next run
;; must not see (tests/it/limits.rs).

(component
  (core module $Counter
    (global $n (mut i32) (i32.const 0))
    (func (export "bump") (result i32)
      (global.set $n (i32.add (global.get $n) (i32.const 1)))
      (global.get $n)))
  (core instance $counter (instantiate $Counter))
  (func (export "bump") (result s32) (canon lift (core func $counter "bump"))))
