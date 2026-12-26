### Changes

- The release runs the GitHub plugin v2.1.0-beta.4, a beta for tehas 2.3.
- The reads of changed tickets, blueprints and pull requests no longer pass over
  one that is touched while its list is read. One touched in the last seconds
  comes with a later read, in general within a minute, and `readUpTo` of the MCP
  server's ticket tools waits for it (tehas-app/tehas-plugin-github#406,
  tehas-app/tehas-plugin-github#408).
- A changed ticket's title and text, and who last edited it, come from one
  answer of GitHub.
- An edit whose account GitHub no longer names is told as made by `ghost`, in
  the notes of a ticket on the board too. A ticket's note names its editor with
  that edit's own time, and no editor where no version of the edit shows the
  note's text.
- The read of changed pull requests reads those of the repository first. One
  from a fork that closes more than fifty issues comes with the same read or a
  later one, whole. At most twenty such wait at a time. Where more wait, some are
  left out, and the adapter host's log names each; one that is left out comes
  again when it changes. Where very long texts fill the answers of several reads
  in a row, some can be left out too; that was shown with a made-up site, not
  seen at GitHub.
- The recent tags come newest first by the date of the commit each names, and the
  read says that there are more where the list was cut short
  (tehas-app/tehas-plugin-github#346).
- The search for a ticket by its marker says that there is none only where the
  lists it read stood still; otherwise it says that it does not know. A ticket
  whose notes it cannot read whole no longer stops the search for a question or
  a park of another ticket.
- The start of a cycle also holds the issue's last edit, its time and its
  editor, to the one its approval was judged with. When it stops for a later
  edit, the issue is told so, and `tehas:ready` applied again starts it. An
  approval that an earlier version recorded is held to its text and title, as
  before.
- Behind an industry, a start whose read of the issue fails on the way through
  the industry says so in its comment, and that the industry may not know this
  version yet: upgrade the industry first.

### Adopter action

Behind an industry, stay on v2.3.0-beta.2 until a release of tehas-industry
names v2.3.0-beta.3. Upgrade the industry first, then the factory. With an
industry that does not know this version, no cycle starts, and each issue gets a
comment that it could not be read for its text. A factory without an industry is
not concerned.
