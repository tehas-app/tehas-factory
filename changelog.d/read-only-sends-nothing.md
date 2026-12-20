### Changes

- A read-only instance (`TEHAS_READ_ONLY=on`) writes nothing to GitHub, as the
  manual says. It still reads. The tidy at the end of a poll, the shipped mark of the status
  run, `tehas labels`, `tehas stop`, the labels of `tehas setup`, the comments
  of a planning turn, the filing of a plan as a new issue and the preview's
  notice in a pull request still wrote with the setting on. Each now prints
  `read-only: would send ...`, keeps the line in `state/read-only.log` and
  writes nothing. A plan that was not filed is said as not filed. An instance
  that does not set it is unchanged.
