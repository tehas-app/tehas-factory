### Changes

- The plugin gate and the MCP server answer 431 to a request head over 8 KB, where before they read a few KB past the limit when the head ended there.
