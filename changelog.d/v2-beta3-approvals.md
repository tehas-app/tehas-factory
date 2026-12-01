### Changes

- A use of an approval now rests on a row that holds proof. A refresh, the
  retry of a cycle a provider outage parked, a refine, the millwright's
  finish, the poll's automatic finish and a cycle's start from the unit
  accept only an approval whose row holds the proof of its event or the
  host's own, and whose account stands on the list of accounts that may
  label at that moment.
- A retry or a refine of a parked cycle rests on the approval its own
  cycle started from, not on a newer one: the store copies the root's
  proof to the retry row, a retry row is no base of its own, and a row of
  no proof starts nothing. An approval recorded without the claim's event
  is no longer a base a cycle starts from: the issue waits for a person,
  and is told so once.
