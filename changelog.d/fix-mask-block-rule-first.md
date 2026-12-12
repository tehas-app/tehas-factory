### Changes

- The key block rule runs before secret values are hidden, in the console mask, the mask of a log's lines and the MCP server's mask, its events answer included. A secret value of several lines counts as one value per line toward the most the MCP server takes, and a server given more does not start.
- The mask of a log's lines judges a line the mask marked by its mark, and keeps the plain lines after it. The start of an entry's text in the console is cut at the end of a line.
- A name given to the mask with `--private` that holds `*`, `[` or `]` is refused, and the command stops.
- A private key printed over several entries of the console is masked in each of them: while its header is written without its footer, the console writes each line shaped as a key's body as `***`.
- A text masked again keeps a private key's header and footer as the first mask wrote them.
- A name given to the mask with `--private` that is a piece of a private key's header or footer line is refused, and the command stops.
- An open private key keeps its type until its own footer: a header of any type opens a key of its words, a footer closes only the last open key of its own words, a key of its own type opened inside it closes with its own footer, and the lines read while a key is open are hidden as one text before the lines shaped as a key's body are written.
- The console writer, the reader that seeds itself from a written file and the MCP server's events answer now judge the lines of an open key by one rule: a footer counts only at the start of its own text's line, a key that stands open ages out 2048 lines after the latest header so the events answer speaks again past it, and the file lines the mask never reads, the clip's `[...]` line and the status lines among them, are counted too.
