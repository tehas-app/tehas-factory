### Changes

- `tehas plugin check`, `tehas plugin review` and `tehas update` refuse an adapter whose route of kind `graphql` names an operation its `dist/operations.json` does not hold, or holds as another type, a query when the route leaves its type out (#4569).
