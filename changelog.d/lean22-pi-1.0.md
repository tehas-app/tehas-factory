### Changes

- Since 2.4 the lean driver is the only driver, so a cycle record that names
  no driver reads as lean, as an approval written before 2.4 does. The store
  keeps the driver with every new start it writes.
