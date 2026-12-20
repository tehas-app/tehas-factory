### Changes

- When the computer shuts down, the adapter host now stops after the cycles
  of its user. Until now both were stopped at the same moment, so a cycle
  could not report its end. It can now, if it is done within the time the
  system gives it. That is 5 seconds on Ubuntu, and stopping the cycle's
  container alone may take 10, so `tehas drain --wait 3600` before a shutdown
  stays the safe way.

### Adopter action

The order is in the adapter host's unit, which root writes. Coming from 2.1,
the `plugins` run that 2.2 asks for anyway brings it. Coming from
2.2.0-beta.1, bring root's copy of tehas to this version and run
`sudo /opt/tehas/bootstrap.sh plugins <user>` once for each instance; "Root
runs its own copy" in the manual has the commands. It restarts the adapter
host and needs no new login. If it ends on `runs with NoNewPrivs 0`, run it
again: it looked at the new process before systemd had set it up.
`tehas update` does not ask for this run. Without it the factory works as
before, and so does a shutdown.
