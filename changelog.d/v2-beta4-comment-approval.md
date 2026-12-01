### Changes

- Comment approval, off by default: with `TEHAS_COMMENT_APPROVAL=on`, a person
  on the allowed list can start an issue with a comment, when no label event of
  an allowed account credits the start. The comment's whole text is the one line
  `Start #<number> on <sum>`, with the issue's number and the sum of its title
  and its text as written, hidden notes included, filled in, a period at the
  end or none, and nothing else: any other
  text, a quote or a second line approves nothing. The line must not be
  indented: only up to three plain spaces may stand before it, and a line that
  starts with a tab or with four or more spaces approves nothing. The comment
  counts only on an issue that carries `tehas:ready` or `tehas:blocked`,
  applied by any account.
  When tehas refuses an approval comment, its reply on the issue gives the line
  to copy with the number and the sum filled in. The newest such comment by an
  account on the list stands; a comment edited after it was written approves
  nothing, and a comment that started a cycle never does again: before the cycle
  starts, tehas posts a comment naming it, and the state store keeps the
  comment's id, so a copy of the store put back cannot use it twice. A start
  whose naming comment cannot be posted does not run. An issue whose comments
  cannot be read waits for a later poll with its label on. Every start of the
  issue spends the comments written before it. The start is recorded as the person's,
  the same as a label's: a row of how `approved` carries the proof `event` when
  it rests on a label event, `comment` when it rests on an approval comment, and
  how `host` carries `host`; the retry row after a provider outage copies the
  proof of the row it rests on, and only a row whose proof stands starts a cycle
  or is rested on. Off, the poll reads no comments for approval and behaves as
  before: a comment approves nothing.
