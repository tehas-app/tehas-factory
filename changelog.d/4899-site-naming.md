### Changes

- The adapter host now names the served repository to the plugin once,
  at load, before the instance hears its first call. The words come from
  the instance's own setting, and only the release's own rules for a
  repository are accepted; a setting that gives none names none. With
  the naming in place the plugin can write the repository into the words
  it answers with: the cite of an item, its page, the page that files a
  ticket, the files a text links to, and the meter, instead of answering
  them unwired. A plugin built before the naming carries no such export:
  it still loads and serves exactly as it did, and the host names it
  nothing for that.
