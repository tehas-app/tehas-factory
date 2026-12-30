### Changes

- The read server's log has the last counts of a key that was taken out. The server hands its counts over once a minute, and those that came behind the next look at the list of keys were dropped, with "1 lines of the server were not taken" in the journal. Reads of logs were not touched: each is written down before the log is sent (#5939).
