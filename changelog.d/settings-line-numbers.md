### Changes

- When the shell cannot read a line of `instance.env`, `~/.config/tehas/env` or `~/.config/tehas/adapter-sock.env`, tehas says the file and the line's number and not the shell's own words. What the files set is loaded as before.
- What one of these files prints itself is no longer shown, in a login shell, in a unit's log or by a command.
- When `~/.config/tehas/env` or `adapter-sock.env` ends the shell that reads it, that shell says in most cases which file did.
- `cargo xtask config-check --env` names a setting only when its name starts as tehas's own do, and says the line's number otherwise.
- The reply to a finish that ended without a reason of its own says so in fixed words.

### Adopter action

This is for you only if one of your settings files prints something on purpose. Look for a line with `echo` or `printf` in `instance.env` in your instance directory, `~/.config/tehas/env` and `~/.config/tehas/adapter-sock.env`: `grep -nE 'echo|printf' <file>`. No such line: nothing to do.

Take the printing out. tehas never used it, and it is not shown any more. Do not send it to standard error instead: tehas takes that for a complaint of the shell. A command whose output becomes a value, as in `NAME=$(printf ...)`, prints nothing itself and can stay.

To see that it worked, run the `grep` again, then open a new login shell: no line that starts with `tehas:` names one of the files.
