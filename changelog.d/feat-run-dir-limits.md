### Changes

- A run's `/out` and `/work` now hold 1 GiB together: a write that would
  cross the run's total is refused with `too-large` before anything is
  made, the bytes written before it stand, and the run goes on.
- Run directories a killed or crashed run left standing are swept away
  when the operator's door starts. A directory the sweep cannot take is
  reported where it stands and never stops the door from starting.
