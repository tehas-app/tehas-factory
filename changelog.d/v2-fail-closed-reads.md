### Changes

- A GitHub rate limit that answers tehas's own curl calls with a 403 now
  reads as a spent budget, not as a missing permission. This covers
  `tehas setup`, `tehasbot github-token` and `console pins`. A 403 whose rate
  headers say the budget is spent, or that names a time to wait, now says
  `the budget is spent until later`. A 403 with budget left still says
  `this actor may not do this`.
