### Changes

- The contract's adapter-upstream lead and the upstream comment of the
  example settings file now say what the adapter host sends, now that
  the unit hands the four upstream settings over to it: with an
  upstream named the host sends, through that upstream and over the
  pinned mutual TLS, the requests its adapters make and the token mint
  the factory asks for; with `direct` it sends nothing to an upstream
  (tehas-app/tehas-factory#4851).
