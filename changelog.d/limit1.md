### Changes

- `tehas setup --new-app` asks every 20 seconds, not every 5, whether the new
  app is installed. Its wait takes at most 31 of the 60 questions that GitHub
  answers an hour without a sign-in.
- Where setup asks the adapter about the app and GitHub answers that no
  requests are left until a time, setup names that time and says to go on
  after it. It no longer speaks of the host's clock or of a spent code there.
  `tehasbot adapter-token` names the time too.
- `tehas setup --new-app` no longer calls the app's code spent after a site
  that failed, an answer that could not be read or a request that was refused.
  It says that this is not known, and what to do in both cases.
- A token that GitHub refuses with such an answer ends as a used-up limit. A
  sign-in does not, neither at the exchange of its code nor at the question
  who has signed in: it ends with "the answer does not agree with itself".
- Where the adapter host reads GitHub's answer itself, it tells a time at least
  a minute and at most an hour away. A time that an industry gives is shown as
  it came.
