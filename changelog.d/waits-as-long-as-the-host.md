### Changes

- A command waits for the adapter host as long as the host may work on a
  call, 29 seconds and 2 more for its word, or until the call's own
  deadline. It gave up after 5 seconds before, so a read of many pages, or
  any slow answer of GitHub, ended as a timeout although the answer was on
  its way. A host that hangs still stops a command after 5 seconds at its
  start, and a stop still ends a start or a poll at once while it waits.
- A start that got no answer says the time a try really had: `no answer
  within 29s`, where it said 60. A stop during the label change of a restart
  is logged as `a stop ended it`, not as 3 tries.
- After a stop, each call of a cycle's report ends at its bound of 20
  seconds again (`TEHAS_CYCLE_STOP_GH_WAIT`) and is tried once. The bound
  was read and then given to nobody.
- The record of served calls that the live run reads names the outcome of a
  call that failed, such as `not-found` or `forbidden`, where it said `ok`.
  A write of several parts that stopped at one counts as failed too. A failed
  call no longer dates a row of the ledger.
