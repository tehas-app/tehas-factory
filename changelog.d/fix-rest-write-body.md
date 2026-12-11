### Changes

- The adapter host now sends the body of a REST write (POST, PATCH, PUT
  or DELETE) up to 512 KiB, room for the longest GitHub comment. Before,
  it refused every REST write that carried a body. A GET or HEAD still
  takes no body (#3327).
