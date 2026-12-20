### Changes

- With `TEHAS_WORK_IMAGES=on`, an issue whose pictures pass the limit of 10 MB
  starts its cycle again: the picture that does not fit is left out and named
  with its reason, as in 2.1. Such an issue started no cycle before. A text
  file or an archive over its limit is left out in the same way, and the page
  of an item's files says that a file is over the limit, where it said that the
  file is tried again.
- An answer of the adapter host that is longer than one frame of its socket
  (1 MiB) is told as cut. It broke the connection before, and the command
  said that the work asked about ended in error. A comment edited many times
  with long texts now holds its own issue alone.
