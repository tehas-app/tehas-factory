### Changes

- `TEHAS_TEXT_WAIT` bounds the read of the issue's text alone. The handles the read goes through are made first, within the adapter host's own bounds, so a slow first connection or token no longer uses up the wait before the read is sent.
