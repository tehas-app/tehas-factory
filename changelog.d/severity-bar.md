### Changes

- No cycle goes by `PI_ENSEMBLE_REVIEW_THRESHOLD` or by a severity that `AGENTS.md` names any more. Of what the review of lean, the one driver of 2.4, finds, only findings of grade CRITICAL and HIGH that a check proved hold a pull request back. The manual says so now, and the example instance has the setting no more. In a session of `tehas dev` the code review that a person asks for still goes by both.

### Adopter action

- Look whether `instance.env` sets `PI_ENSEMBLE_REVIEW_THRESHOLD`, or `AGENTS.md` names the severity that blocks. Cycles start as before with either. With MEDIUM or LOW set there, findings down to that grade held a change back before; now those below HIGH are only listed in the pull request. With CRITICAL, findings of grade HIGH let a change pass; now one that a check proved can hold it back. Read the list of findings before you merge.
