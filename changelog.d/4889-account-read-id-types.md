### Changes

- The located rule now admits the account read by id with a variable only
  when the table declares that variable a number or a big id: a variable of
  any other declared type, and a path variable the table never declared, are
  refused at load, while the literal of decimal digits keeps its place. The
  read of the account of a login is as before. A law holds the two admitted
  types and the refusals around them. (tehas-app/tehas-factory#4889)
