### Changes

- A change of an issue's text or title after its approval counts by the user id on record. When it is by a listed login with another id, without one, or with none on record, the issue starts nothing until the login counts or a person applies the label again; the dispatcher's log and `tehas status` say why and what to do. Where tehas took the label off meanwhile, as from a part of an approved epic, only the label applied again starts it. An edit by a listed person leaves an approval by label as it was. An approval comment and `tehas start` hold only for the title and text they were given on, whoever changes them.
- `tehas update` prints each listed login with the user id that it records for the first time.
