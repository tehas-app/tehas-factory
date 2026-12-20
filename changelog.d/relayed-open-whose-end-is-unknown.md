### Changes

- When a cycle opens an issue through the relay and the site does not
  answer, the relay looks for the issue by its title. When that search
  gives other hits but not this one, the agent no longer reads that the
  relay could not create the issue: the index lags a write the site may
  have taken, so the issue may be there. The agent now reads that the
  issue may have been opened and its end is not known, and to look
  through the open issues for its title before asking again, as it
  already did for a comment or an edit. An open the site surely refused
  still says it could not be made.
