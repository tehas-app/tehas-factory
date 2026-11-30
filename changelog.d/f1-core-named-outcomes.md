### Changes

- When the status snapshot cannot read its issues from GitHub, the host's
  record of failed calls now holds the kind the answer named instead of a
  kind read back out of the logged words. Six lines can now show where
  the reads of the status queue before could only show
  `a call to GitHub failed`: a spent budget shows `GitHub's rate limit
  was reached`, a call the site did not answer in time shows `GitHub did
  not answer in time`, an unreachable site `GitHub could not be reached`,
  a server failure `GitHub failed with a server error`, a refusal
  `GitHub refused the call`, and an answer that does not read `GitHub's
  answer could not be read`. The tidy's search keeps classifying from its
  logged words as before.
