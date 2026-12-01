### Adopter action

An approval given before this update holds no proof. It starts no new
cycle, and a cycle it started gets no refresh, outage retry, refine or
automatic finish: each stops and waits for a person. Approve again each
issue you want worked. A start by hand with `tehas start` is exempt.

With the default settings the millwright is the factory's own app, and its
own `tehas:ready` or `tehas:plan` is never the millwright's. An epic grant
through the millwright (`TEHAS_MILLWRIGHT_EPICS=on`) now needs a second app
as the millwright: set `TEHAS_MILLWRIGHT_APP` to its login.
