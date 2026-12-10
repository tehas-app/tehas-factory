### Changes

- `tehas plugin check`, `tehas plugin review` and `tehas update` refuse an adapter whose route of kind `graphql` names an operation its `dist/operations.json` does not hold, or holds as another type, a query when the route leaves its type out (#4569).
- They also refuse an adapter whose `dist/operations.json` names an operation twice, or whose `dist/routes.json` gives a port method or an intent field twice, or declares a variable twice in one route. Before, a repeated name was read one way or the other without a word (#4569).

### Adopter action

If you write an adapter, check its route table before you release it. A route of kind `graphql` must name an operation of `dist/operations.json`, of the route's type. No operation name, port method or intent field may be given twice, and no route may declare a variable twice. Fix the table and the list until `tehas plugin check` accepts them: `tehas plugin review` and `tehas update` refuse them otherwise.
