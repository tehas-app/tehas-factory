;; Grows what counts in a run's memory: a linear memory of one core
;; instance, one of a second core instance, and a table (tests/it/limits.rs).
;; Each export answers what memory.grow or table.grow answers.

(component
  (core module $Grower
    (memory 1)
    (table 1 funcref)
    (func (export "grow") (param $pages i32) (result i32)
      (memory.grow (local.get $pages)))
    (func (export "grow-table") (param $elements i32) (result i32)
      (table.grow (ref.null func) (local.get $elements))))
  (core instance $a (instantiate $Grower))
  (core instance $b (instantiate $Grower))
  (func (export "grow") (param "pages" u32) (result s32)
    (canon lift (core func $a "grow")))
  (func (export "grow-other") (param "pages" u32) (result s32)
    (canon lift (core func $b "grow")))
  (func (export "grow-table") (param "elements" u32) (result s32)
    (canon lift (core func $a "grow-table"))))
