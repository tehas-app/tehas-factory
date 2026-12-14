### Changes

- The host now takes the release's default entry of the adapter's
  plugin through the signed vetted list's own acceptance path, not
  through the release signature alone (tehas-app/tehas-factory#4792).
  The entry rides a candidate list that carries its serial and, when
  the release's file names one, its expiry; the verifier port must
  answer for it as for any other candidate, an unsigned list is
  refused with the port's own word, and the serial floor holds the
  candidate only at or over the highest accepted serial. On a revoked
  entry the host falls back to the newest entry that is not revoked,
  and with none left the adapter is held with the cause named. An
  expired taken list turns off the auto-approval of new commits alone:
  the last approved adapter keeps running on its entry. Part of
  tehas-app/tehas-factory#4792.
