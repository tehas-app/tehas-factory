### Changes

- install.sh reads the old control issue before any unit starts and carries a live pause to the host pause flag, saying so; `tehas resume` lifts a carried pause. The read has its once per host: the marker of the read stands whether or not a pause was found, so a second install reads nothing. An issue that cannot be read, and a flag or a marker that cannot be written, stop install.sh with 69 so no unit starts or restarts; the next run reads again.
