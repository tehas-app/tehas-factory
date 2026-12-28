### Changes

- Tehas says early when a `pi-spec v1` block asks for something the lean driver
  cannot deliver: a test in a tests folder, which the driver takes back, a
  criterion with `verify` `manual`, or the size `L`. One line for each criterion
  names it and says what to write instead. It stands in the question under a
  drafted plan, and once in the comment of a cycle's start. Nothing is refused
  for it.
- The planner's briefs no longer ask for a test file for each criterion. They
  ask for what can be seen to happen, or for a test beside the source.
