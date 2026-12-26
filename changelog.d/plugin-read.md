### Changes

- `tehas plugin`, its `review`, `skills`, `check` and `test`, and `tehas update`
  show a character of a plugin's text that is not seen, or that turns the order
  of a line, by its code, such as `\u{202e}`. A joiner shows so too, in an
  emoji and in the words of Persian, Hindi and others, and so does U+FE0F, which
  many emoji have at their end. With `--json` each text stays as it is.
- `tehas plugin review` and `check` have a `warning:` line for each such
  character in the manifest and in a skill's file, with its place, and `tehas
  plugin skills` has one for a skill's file. It refuses nothing, no exit
  status changes, and a chat gets the skill's text as it is. Of the manifest
  and of the skills' files 100 are listed each, and a last line says so where
  there are more.
- The reading of a plugin's commit has limits: 120 seconds, and 300 for all
  plugins of one update, 16 MiB of file names, and 10,000 files and 128 MiB in
  `dist/`. A commit past a size, or one that holds a file of `dist/` more than
  once, is refused with why. At most 100 reasons are said of one commit.
- `tehas update` cleans up the plugins' stores after it has read them all, in
  what is left of the 300 seconds, 120 at most for each, and says so where that
  was too little.
- Where the time of its review runs out, `tehas plugin review`, `enable` and
  `update` write no setting, exit 1 and say to try again. Where the step after
  the yes runs out of time, the settings are written, and `enable` and `update`
  exit 1 and say to run `tehas update`.
- Where the time runs out in `tehas update`, it says that the plugin is not known
  now. At the commit it was read at before, the plugin stays as it was: one that
  is on stays on. One whose pin moved is off until it was read, and `tehas
  update` ends with 1: cycle starts may be held for it, and `tehas plugin
  disable` lets them go on. A plugin with close to 10,000 files may not be read
  in time on a slow host.
