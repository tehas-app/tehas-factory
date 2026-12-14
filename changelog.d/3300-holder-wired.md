### Changes

- The holder is wired: the host program asks the door now. When the
  `plugins` switch is on and a pinned plugin's manifest names the start
  hook, the dispatcher asks the door once for the issue before it starts
  a cycle. No answer is never `allow`: a refusal drops the start as the
  plugin's own answer refused it, and every other ending holds the start.
  A held issue is booked once, in the order first held, in the kept gate
  book; the status page and the health step read that book, so the held
  book names the issue, says the plugin and the reason, and gives the
  clearing words; and when systemd gives up restarting the operator, the
  crash loop alert names each held issue once and in that order. A
  person's lift, `tehas phase lift <issue>`, always works, with the
  operator down or not: it touches only the kept book, the door's socket
  is never opened by it, the start goes by with the door never asked, and
  the lift is spent once it has carried its start, after which a later
  no-answer can hold the issue again. Nothing turns the gate on by
  itself: pins are opt-in, and a plugin whose manifest names no start
  hook is never the gate's (tehas-app/tehas-factory#3300).
