### Changes

- A refusal of a plugin manifest, of an annex package, or of an entry of
  an annex folder now quotes a text it copies unless the text is a well
  formed key, name, word or path. It escapes every character that does
  not print or prints blank, and cuts the text to 48 printed characters,
  with `…` where it was cut. A malformed index line shows the part
  around its first fault, and a long path keeps its end.
