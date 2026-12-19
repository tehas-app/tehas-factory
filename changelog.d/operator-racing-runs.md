### Changes

- A plugin write to `/state` whose bytes the disk refused after the file
  was made no longer leaves that empty file behind. Such a write already
  took back the directories it had made; now it takes back the file it
  made new too, so a write that answered failure keeps nothing under
  `/state`: no husks of failed writes stand there, and their bytes and
  entries do not spend the plugin's totals for good. A file that stood
  before the write stays there, but its old contents are gone, as before.
