### Changes

- A poll sees a short helper program end within about a millisecond, where it waited up to 20 ms before. A poll starts about 40 of them, so polls get faster. Time limits, the grace after TERM and the KILL work as before (#6370).
