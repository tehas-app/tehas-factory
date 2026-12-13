### Changes

- The host now holds back container api asks that name a change operation
  or carry a flag the rule cannot read, whatever order the words arrive
  in. A method word standing ahead of the ask no longer hides a change,
  and an api ask carrying a long flag the rule cannot read, an
  abbreviation of a known flag included, decides as a write instead of
  reading.
- A read-only host now answers api asks that only shape their answer (a
  filter, a template, an age, paging, headers, silence), while any flag
  the rule cannot read stays held back.
- The word graphql speaks as the ask itself only where the call carries it
  as its own word: as the value of the filter, the template or the age it
  says nothing, and a field or method word beside it decides the call.
- A graphql ask now reads only when the host can read its document: a
  query given plain after its flag word that names no mutation. A
  document carried by an input flag, asked for from a file with an at
  sign or from standard input with a bare dash is text the rule cannot
  read, and such an ask is held back as a write. The variable flag
  carries no document at all, so what stands behind it is no query.
- An ask that assigns its query twice is read by the host only as the
  assignment that stands last, and an assignment through the variable flag
  holds the ask back as a write in every form it joins, the value written
  joined to the flag itself included.
