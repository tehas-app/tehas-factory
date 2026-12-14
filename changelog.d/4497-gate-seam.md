### Changes

- When the plugin gate decides which entry runs, it now builds every
  case through the one blessed seam and never by hand, and the
  immutable id behind the blessed mark is read from the code host's own
  answer for the repository the plugin's entries name, never from the
  plugin, the manifest or the vetted list's text; where the host cannot
  ask, the gate passes none and the seam answers not blessed. A law at
  the gate proves a hand built case cannot reach the decision. No host
  program calls that decision yet: the switch's caller arrives with the
  rest of the plugin line (tehas-app/tehas-factory#4497, part of
  tehas-app/tehas-factory#4479).
