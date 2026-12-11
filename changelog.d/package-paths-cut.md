### Changes

- A refusal of a plugin manifest, a skill's frontmatter, the vetted list,
  an annex package, or an entry of an annex folder now quotes a text it
  copies unless the text passed a grammar check, as a well formed key,
  name, word, id or ask, and is at most 48 characters. It escapes every
  character that does not print or prints blank, and cuts the text to 48
  printed characters, with `…` where it was cut. A path of a package
  index is always quoted and keeps its start. A schema path and an entry
  of an annex folder keep their end. A malformed index line shows its
  first fault, with at most 16 printed characters before it.
