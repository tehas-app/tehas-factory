### Changes

- The 1.x plugin context schema and the 1.x hook verdict schema are gone from `api/`, with their samples: no part of 2.x writes the context and the 2.x run path has no hook, no tar reader and no `/out` verdict, so nothing wrote or read these shapes. The gate's reader keeps its shape laws beside the code. (#4528)
