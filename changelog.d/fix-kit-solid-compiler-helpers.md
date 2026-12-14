### Changes

- A plugin view written in Solid JSX now checks when it binds a handler
  as a value or draws a link or a form. The kit's Solid exports the two
  helpers its compiler writes for them, `addEvent` and `claimElement`,
  so `tehas plugin check` no longer refuses `onClick={props.press}`,
  `<a href>` and `<form action>` for importing a name the kit lacks
  (#4756).
