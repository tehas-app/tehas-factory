### Changes

- A blessed id counts only as the code host's answer for the repository
  the vetted entry names. The seam that answers whether a plugin is
  blessed now takes the code host's answer for a repository in place of
  a bare id. Its one constructor takes the numeric repository id the
  code host answers as `id`, a JSON integer, and a `node_id` is not
  read. It ties the id to the repository asked and to the code host's
  own `full_name` for it, byte for byte; the gate call site carries
  the duty that the answer is its own read of the code host. A case is
  built only through the seam and cannot be changed after it. A
  vetted entry names its repository as the code host answers it: an
  answer for another name, a renamed repository's new name or another
  case is refused, naming both spellings. A plugin is blessed only when
  every entry the host holds of it carries the mark and names the
  repository the answer was asked for, and the release's blessed list
  names the id the code host answered. An entry naming one repository
  with the id of another is not blessed, an answer that is not whole is
  refused, naming the field, an answer in which any object names a key
  twice is refused, naming the key, and a host that cannot ask the code
  host blesses nobody. Part of tehas-app/tehas-factory#4497.

Nothing to do for adopters: no setting changes and no command changes.
