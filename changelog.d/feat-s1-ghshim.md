### Changes

- A read only instance now checks every gh api ask for a field or a method in
  every shape they arrive, including one written joined to its flag, so such a
  call is held back and named like any other write.
