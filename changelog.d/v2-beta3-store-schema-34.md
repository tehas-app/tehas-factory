### Changes

- The state store moves to schema 34 (`tehas update` migrates it): `approvals.body_form` says what an approval's sum sums. Every row of before has none, and a start after the update writes `raw`, the sum of the text as GitHub holds it.

### Adopter action

With the default settings, an epic grant through the millwright needs its own app (`TEHAS_MILLWRIGHT_APP`), because the bot's own ready never grants epic parts.
