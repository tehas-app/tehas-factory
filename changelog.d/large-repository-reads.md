### Changes

- A running refresh on a pull request with a long history no longer ends the poll. When the label events of the pull request cannot be read, its `tehas:refreshing` stays, the log says so once a poll, and the poll goes on.
- A retry with all its comments starts in a repository with more than 1000 pull requests. It asks for the bot's pull requests updated since the issue was created, and where that list cannot be read the log names the list, not the comments.
- The lists of work in `tehas status` are read in a repository with more than 1000 open issues. The status run asks one list for each of the six labels it watches, so it makes six requests for them where a small repository needed one.
- The state labels come off closed issues in a repository with a long owner and name too. The search is asked in parts there.
- **File as a new issue** finds a plan that an earlier try may have filed also when its title has an accented letter or an apostrophe, or is long. The look asks for the whole title first, as before, and only where the search refuses it for the plain words of the title. A title with no plain word at all is still refused by the search, and nothing is filed then.
