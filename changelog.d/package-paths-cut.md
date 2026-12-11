### Changes

- A refusal of a plugin manifest, a skill's frontmatter, the vetted list
  or its default entries, an annex package, an entry of an annex folder,
  dist vetting, or a plugin's commit or folder as `tehas update` and
  `tehas plugin` read it now quotes a text it copies unless the text
  passed a grammar check, as a
  well formed key, name, word, id, ask or dist path, and is at most 48
  characters. A parser's message that can hold the file's own characters
  is always quoted, the HTML tokenizer's among them; one of fixed words,
  why a manifest is not JSON or an address does not parse, shows as it
  is. It escapes every
  character that does not print or prints blank, and cuts the text to 48
  printed characters, with `…` where it was cut. A path of a package
  index or of a plugin's commit or folder is always quoted and keeps its
  start. A schema path and an entry of an annex folder keep their end. A
  malformed index line shows whole when it fits, else its first fault
  with at most 16 printed characters before it.
