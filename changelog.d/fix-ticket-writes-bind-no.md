### Changes

- A ticket write now names its issue to the adapter host, beside its key, as a blueprint or a change write does. A route shared by tickets, blueprints and changes that binds the issue now holds a plugin's write to the issue the call names: a write the plugin sends to any other issue is refused with nothing sent. A ticket of a tracker of its own names no issue number, so its write is refused on such a route (#3327).
