### Changes

- With `TEHAS_MILLWRIGHT_EPICS=on`, a person's `tehas:ready` on an epic covers the sub-issues that were open at that moment, with the titles and texts they had. A sub-issue written after it, one whose title or text anyone changed after it, the person's own account included, and one that was opened again after it no longer start on the millwright's `tehas:ready`: the label comes off, and the log and one comment on the issue say why and which label goes on. The millwright may still plan a sub-issue of an approved epic, but the new plan then waits for a person (tehas-app/tehas-factory#5821).
- Known limit: tehas does not see when an issue was linked to an epic. An issue written before the approval, and open and unchanged since, still starts on the millwright's `tehas:ready` when it is linked to the epic after the approval. It may be one an agent filed and no person has read, so look at the list of parts of an epic you approved (tehas-app/tehas-factory#5821).

### Adopter action

- Who is concerned: a host with `TEHAS_MILLWRIGHT_EPICS=on` and a second app as the millwright (`TEHAS_MILLWRIGHT_APP`), where the millwright plans, files or opens again parts of an epic. Any other host has nothing to do.
- What to do: once a part has its plan, read it and apply `tehas:ready` to that part. To approve all the parts of an epic as they stand, apply `tehas:ready` to the epic again; the millwright then applies its own label to the parts as before.
- How to see that it worked: the part starts at the next poll with room. A part that still waits has a comment that begins "Tehas took `tehas:ready` off this issue" and says what changed after the approval (tehas-app/tehas-factory#5821).
