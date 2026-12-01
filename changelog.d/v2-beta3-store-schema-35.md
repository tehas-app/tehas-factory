### Changes

- The state store moves to schema 35 (`tehas update` migrates it). A start on a label records the label event, the label and how far it used up the issue's label applications. A label applied at or before that time starts nothing again, even when a failed write left it on the issue or a cycle never ran.
- A start on `tehas:blocked` is recorded as `tehas:blocked`, not as `tehas:ready`.
- What a start uses up covers every granting label, `tehas:lean` and `tehas:classic` alike: after a start, a label applied before it starts nothing again, in the lean default and in classic mode.
- A start whose label event or time cannot be read again at the claim starts nothing.
- A cycle takes `needs-human-attention` off when the start answered it: the poll saw the label on a whole label list, or the start is an answer, a reply, an outage retry, or made by hand. Any other start that finds the label refuses to start, the log says why, and the label waits for an answer and a new approval.
