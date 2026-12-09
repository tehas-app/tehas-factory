### Changes

- An embedded UI plugin's view may call its own annex through the host.
  The view sends `request` and `subscribe` on its port, and the host
  relays them to that plugin's own annex alone, answering with `response`,
  one `event` per stream event and one `end` when a stream stops. A path
  is relative to the annex's own API, the view never holds the annex key
  or the person's credential, and no message names another site. This
  release's element answers these calls `unknown` until the relay ships
  (#4485).
