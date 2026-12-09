### Changes

- A blessed id counts only as the code host's answer for the repository
  the vetted entry names. The seam that answers whether a plugin is
  blessed now takes the code host's answer for that repository, asked
  by the gate itself, in place of a bare id, and it takes the id from
  the answer's `node_id` alone, never from the plugin, its manifest or
  the vetted list's text. A plugin is blessed only when every entry the
  host holds of it carries the mark and names the repository the answer
  was asked for, and the release's blessed list names the id the code
  host answered. An entry naming one repository with the id of another
  is not blessed, an answer that is not whole is refused, naming the
  field, and a host that cannot ask the code host blesses nobody. Part
  of tehas-app/tehas-factory#4497.

Nothing to do for adopters: no setting changes and no command changes.
