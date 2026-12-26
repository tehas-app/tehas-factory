### Changes

- The pages always ask search engines not to list them. A factory that had `TEHAS_SITE_INDEXING=on` asks them too after the update: every answer of its docs server says `noindex`, `/robots.txt` disallows everything, and `/sitemap.xml` is gone.
- The site counts no visitors: no page loads a script of another site. `tehas analytics`, the factory's own runs, stays as it is.
- The settings `TEHAS_SITE_INDEXING`, `TEHAS_SITE_ANALYTICS_SRC`, `TEHAS_SITE_ANALYTICS_NAME` and `TEHAS_SITE_ANALYTICS_COOKIE` stay valid until 3.0, with any value; they do nothing, and each load of the settings, so each command, says so once. `TEHAS_SITE_CONSOLE` stays.

### Adopter action

- If your factory's site is to be listed by search engines, or is to count its visitors, set up a site of its own for that before you update to 2.4. From 2.4 the factory's own pages do neither, and no setting brings it back.
- After the update, take the lines of the four settings out of `instance.env` when it suits you. A cookie notice that stood for the script alone can go.
- A site that was listed can stay in the results of a search engine for a while, without its text: `/robots.txt` keeps the engine from fetching the pages, so it may not read their `noindex`. If you want it out, ask the search engine to remove the site, in its own tool for site owners.
