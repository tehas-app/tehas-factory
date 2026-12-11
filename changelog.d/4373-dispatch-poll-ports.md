### Changes

- Where the poll takes its site from the adapter host, it reads the repository's name through the code host and runs no gh: it does not ask for the GitHub App's token, and a name the code host cannot give stops the poll with the line of an unreadable name. On that path the reads still owed to gh (the poll's refresh reads, auto finish's issue read, the settle of a 1.x write, the label events and the push probe) fail closed, and the poll holds or waits. Where the poll reads GitHub directly, nothing changes (tehas-app/tehas-factory#4373).
