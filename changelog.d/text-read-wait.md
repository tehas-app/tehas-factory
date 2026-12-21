### Changes

- `TEHAS_TEXT_WAIT` bounds the read of the issue's text alone. The handles the read goes through are made first, within the adapter host's own bounds, so a slow first connection or token no longer uses up the wait before the read is sent. When the start cannot read the issue, `tehas work` says the cause: no answer within the wait, an adapter host that could not be reached or did not answer, or a read GitHub refused. Before, every failure to make the handles, and a read that could not reach the site, was said as `GitHub refused the read`.
