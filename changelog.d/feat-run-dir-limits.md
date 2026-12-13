### Changes

- A run's `/out` and `/work` now hold 1 GiB together: a write that would
  cross the run's total is refused with `too-large` before anything is
  made, the bytes written before it stand, and the run goes on.
