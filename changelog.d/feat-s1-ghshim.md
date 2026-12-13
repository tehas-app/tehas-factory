### Changes

- A read only instance now checks every gh api ask for a field or a method in
  every shape they arrive, including one written joined to its flag, so such a
  call is held back and named like any other write.
- A GET that a field word hands over, and a GET beside a graphql ask or a
  mutation text, is still held back as a write.
