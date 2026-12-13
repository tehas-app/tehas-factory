### Changes

- The upstream gate now holds every stamp to the instance that formed it:
  a call whose stamp carries a request id the gate did not form for that
  instance, or no longer holds, goes no further and is told back as an
  unformed upstream request. Genuine calls of an instance answer as
  before.
