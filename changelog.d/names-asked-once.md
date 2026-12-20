### Changes

- A cycle that is stopped on a host with a slow DNS resolver keeps the calls
  of its report, with a `TEHAS_CYCLE_STOP_GH_WAIT` under 29 seconds. Each of
  those calls has 20 seconds unless you set it, and it asked the resolver for
  the hosts of GitHub eight times within them, so a few lost DNS packets could
  take the time before the call was sent. Labels and comments were then missing on the
  issue. It asks once now, and once more for a host that gave no answer. The
  next call asks anew, and the adapter host still checks each address before
  it connects. With `TEHAS_ADAPTER_UPSTREAM` set, the same holds for the name
  of the upstream.
