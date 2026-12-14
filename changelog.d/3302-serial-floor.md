### Changes

- The update no longer lets a second list in under an accepted serial.
  A candidate that carries the stored list's own serial in different
  bytes is the double signing of one serial over two lists, which the
  reader already refuses beside its own state: the update's step now
  refuses it too, discards it, says it with both serials named, and the
  stored pair stays in force. A candidate that brings the accepted list
  again, byte for byte, still verifies and stands, as before.
