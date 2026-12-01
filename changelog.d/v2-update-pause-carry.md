### Changes

- install.sh carries a live pause left on the old control issue to the host pause flag before any unit starts, and says so; the marker of the carry makes it a once-per-host act, and `tehas resume` lifts it. A pause that cannot be carried stops install.sh with 69, so no unit starts or restarts.
