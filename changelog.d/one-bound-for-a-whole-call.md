### Changes

- A read of many issues through the adapter host has one bound for all its
  parts, 29 seconds. Where each issue has an answer of its own, a slow read
  keeps those it had by then; the command gave the whole read up before. A
  write and the question before it share the bound too, so no write goes out
  after the command stopped waiting for it.
- A command gives up after 5 seconds on an adapter host that takes no more
  connections. It waited without an end.
- The host ends a cycle's issue write before the container stops waiting for
  it. When it is not known whether the write was made, the answer says so and
  asks the agent to read the issue first.
- The stop of a cycle whose container runs ends within about 282 seconds also
  when docker and GitHub hang at once, inside the 300 seconds systemd gives it.
  It could take longer, and the cycle was then killed without its report. Two
  stops can still pass the 300 seconds: one during the start of a cycle, which
  waits for the step it is in, such as the product's install, and one that comes
  while docker hangs in a pause or a resume of the container.
- The calls to GitHub in the report of a stopped cycle share 80 seconds. Each
  one after that has 2 seconds.
- The adapter host leaves one line on its log when it refuses an App or token
  call for its scope or its project by itself, without asking its upstream.
