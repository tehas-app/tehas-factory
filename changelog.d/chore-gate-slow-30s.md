### Changes

- `scripts/verify.sh` names every test of the workspace that took over 30 seconds, slowest first, where it named the five slowest. Past 20 it names the 20 slowest and counts the rest on one line. nextest notes a running test every 30 seconds instead of 60, and still ends a hung one after 20 minutes (#6362).
