### Changes

- Since 2.2 the lean driver is the only driver, so a cycle record that names
  no driver now reads as lean. This covers an approval written before 2.2: its
  cycle starts lean, and the store keeps the driver with every new start it
  writes. A start asked for classic by `tehas:classic` or `--driver classic`
  still runs classic through 2.x.
