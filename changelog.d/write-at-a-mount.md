### Changes

- A plugin's write below a directory of its `/out` or `/work` that stands on another mount is answered as a missing file, as a read of that path is. Before, it was refused with the word that the operator could not count the run's directories. Nothing was written there in either case. A write beside such a mount is refused with that word as before.
