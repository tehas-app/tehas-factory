### Changes

- The manual says in one place how long a check may take and what a person sets for a longer one ([How long a check may take](/operating#the-gates-bound-and-the-cycles-at-once)). It said that `TEHAS_VERIFY_TIMEOUT` bounds the gate in a cycle. It does not: a run has 30 minutes there, or `verify.tierMinutes` of `.pi/work.json` from pi-rukas 3.0.1. The setting bounds `tehas check-product --sandbox` alone.

### Adopter action

- If you raised `TEHAS_VERIFY_TIMEOUT` or `budgets.ci.minutes` for a long check: set `verify.tierMinutes` and `budgets.ci.minutes` in `.pi/work.json` to as many minutes as one run needs, merge that, and set `TEHAS_WORK_STALL=21600` in `instance.env`, for a cycle writes nothing while it checks or waits. It worked when the health file names pi-rukas 3.0.1 or later under `checks.harness` and the file on the branch that cycles start from has the minutes.
