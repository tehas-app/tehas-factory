### Changes

- Where the poll takes its site from the adapter host, it reads the repository's name through the code host and runs no gh: it does not ask for the GitHub App's token, and a name the code host cannot give stops the poll with the line of an unreadable name. Where the poll reads GitHub directly, nothing changes (tehas-app/tehas-factory#4373).
