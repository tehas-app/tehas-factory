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
