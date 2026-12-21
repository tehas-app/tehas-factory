### Changes

- A record of served calls that `TEHAS_LIVE_CALLS` switches on for a command stays on for what that command runs: the settings load keeps the word. So `tehas setup` hands it to the `install.sh` it runs, and the `console ids record` of that install writes its served calls to the record too. Before, the load swept the word and these ran with the record off.
