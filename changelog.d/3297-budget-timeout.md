### Changes

- The plugin world's `budget` and `timeout` errors now say which one a
  host call gets when the call's deadline is the run's remaining time:
  the run's time answers `timeout`, whether it ran out during the call
  or before it started, and `budget` names the read, token, module and
  host-call budgets a run can spend (#3297).
