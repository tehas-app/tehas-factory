### Changes

- The adapter host still serves at most 8 connections at once, and now keeps 3 of them for the dispatcher, the console and the MCP server. The cycles' socket, the agent's and the plugin gate's hold the other 5 between them: all running cycles together hold at most 4, and the agent at most 3. So however many cycles run at once, a status poll, a console command and an MCP read are each still served. A connection past its share is closed unread, as the agent's was, and its caller reads it as a host that is not there, with nothing sent.
