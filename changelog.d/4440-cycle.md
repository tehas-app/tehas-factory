### Changes

- The cycle supervisor can read its ports from the operator's adapter:
  with TEHAS_ADAPTER on (the adapter is still being built, and a release
  refuses the setting), its work, cycle, report and finish verbs take their
  handles over the cycle caller's own socket instead of building a GitHub
  site of their own, and an adapter that is down or broken stops the
  command with 78 before any write (#4440).
