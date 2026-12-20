### Changes

- A release from 2.2 on that does not carry its whole adapter is no longer
  installed without it: `tehas update` stops with 78 before it switches, and
  `install.sh` before its first copy, and both name the missing part and what
  to do. An install from a checkout goes on without the adapter as before, and
  so does the way back to a version before 2.2 (tehas-app/tehas-factory#5088).
