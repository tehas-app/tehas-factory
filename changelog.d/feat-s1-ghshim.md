### Changes

- A read only instance now checks every gh api ask for a field or a method in
  every shape they arrive, including one written joined to its flag, so such a
  call is held back and named like any other write.
- A GET that a field word hands over, and a GET beside a graphql ask or a
  mutation text, is still held back as a write.
- A container gh api ask that carries a long flag the rule cannot read is
  held back as a write too.
- The word graphql speaks against a GET only as the ask itself: carried as the
  value of the filter, the template or the age it says nothing, and a field or
  method word beside it decides the call.
- A container gh api graphql ask whose query comes from an input flag, from
  standard input or from a field value beginning with an at sign is held
  back as a write, as the check cannot read it; only a query given plain
  that names no mutation answers as a read.
- A query that is assigned twice is read by the check only as the
  assignment that stands last: a final assignment that begins with an at
  sign, that is a bare dash, or that arrived through the variable flag,
  holds the ask back as a write. A long word the check could not account
  for holds back every grant, the GET and the graphql reads included.
