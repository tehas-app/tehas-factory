### Changes

- A factory with an adapter upstream gets git's identity for its bot account when the ids of its accounts are recorded, by install.sh and by `tehas update`: the login of the `TEHAS_BOT_LOGIN` line and the id recorded for it. Before, no step set it, and the first work cycle stopped with "git user.name and user.email are not set". A login or an id that is not there is named and nothing is written; an identity that is set already is kept.

### Adopter action

On a factory with an adapter upstream that was set up before this release, run `tehas update` once to give git the bot's identity. On a factory with an adapter upstream, install.sh and `tehas update` now stop with exit 78 when the instance has no `TEHAS_BOT_LOGIN` line or no user id is recorded for that login, and name the one that is missing; nothing is installed or updated until it is there.
