### Changes

- With `TEHAS_MILLWRIGHT_EPICS=on`, closing an epic takes a person's `tehas:ready` on it back for good. Before, the old approval counted again as soon as anyone opened the epic again, the millwright included. Now an epic opened again after its approval approves nothing: the millwright neither plans nor starts a sub-issue on it, its label comes off, and the log says why. A cycle that already runs goes on (tehas-app/tehas-factory#5873).
- The manual now says that with `TEHAS_COMMENT_APPROVAL=on` an approval comment starts nothing at a poll that could not read the issue's label history. The issue waits with its label on, as it did before, and the next poll asks again (tehas-app/tehas-factory#5873).

### Adopter action

- Who is concerned: a host with `TEHAS_MILLWRIGHT_EPICS=on` and a second app as the millwright (`TEHAS_MILLWRIGHT_APP`), with an open epic that was closed and opened again after a person applied `tehas:ready` to it. Any other host has nothing to do.
- What to do: if the epic's sub-issues should still go on, look at them and apply `tehas:ready` to the epic again. The millwright then applies its own label to the sub-issues as before.
- How to see that it worked: a sub-issue starts at the next poll with room. One that still waits has a comment that begins "Tehas took `tehas:ready` off this issue" and says that the epic was opened again (tehas-app/tehas-factory#5873).
