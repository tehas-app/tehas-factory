### Changes

- The 1.x plugin context schema and the 1.x hook verdict schema are gone from `api/`, with their samples: the shapes are no longer part of the published plugin standard of 2.1. Nothing in 2.x writes the context, and the 2.x run path has no hook, no tar reader and no `/out` verdict. The gate's own reader of the verdict keeps its shape laws beside its code. (#4528)
