;; A loop that never ends: only the run's time or its fuel stops it
;; (tests/it/limits.rs).

(component
  (core module $Spin
    (func (export "spin")
      (loop $again (br $again))))
  (core instance $spin (instantiate $Spin))
  (func (export "spin") (canon lift (core func $spin "spin"))))
