### Changes

- The line `provider retry:` of a cycle's log names the values that are in force. It took in the product's own `.pi/settings.json`, which Pi does not read in a cycle, and the manual said that a product could change the values there. A product that has such values in its file sees the host's in the line now; the cycles themselves run as before.
- The build of the sandbox image stops when the pinned Pi takes the settings of a project that nobody has trusted. The Pi of this release does not. A cycle rests on that, and a later Pi could have another default.
