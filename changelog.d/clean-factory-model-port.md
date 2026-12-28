### Changes

- The ports have a trait for the server the agents' models answer from, `ModelServer`, with an adapter over curl and a fake for tests. The dispatcher and `tehas setup` ask through it.
