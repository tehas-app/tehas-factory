### Changes

- `bootstrap.sh plugins`, root's step of the plugins part, ends with 1 when the adapter host, or with plugins on the operator, was started and is not seen to serve, or runs without the protections its unit names. A service that a person stopped, or whose program is not there yet, has a line and does not end the run with 1. With plugins off, neither does a container that refuses part of the protections. The run waits up to about a minute for the adapter host to open its sockets, up to two for one of 2.1, and some seconds for the operator, and names one that does not, with the command that shows why. Where the adapter host was started and is down, the last line says so.
- The same run restarts an adapter host or an operator whose process is older than its unit or drop in, starts one that is down, and prints what systemd said where it refused a start or a restart. A service that a person stopped with `systemctl stop` stays stopped, unless the run changes, enables or restarts a unit: the run says so and how to start it.
- Behind an upstream, the alert of `tehasbot health` on the plugin units sends to the state and the journal of the units `tehas-*`, no longer to `tehas adapter check`, which ends with 78 there also when all is well.

### Adopter action

After the update, run root's step of the plugins part again, once for the user of each instance on the host: `sudo /opt/tehas/bootstrap.sh plugins <user>` from a copy at this version. It may take some minutes. Where it ends with 1, its last line names the service, or what stopped the run.
