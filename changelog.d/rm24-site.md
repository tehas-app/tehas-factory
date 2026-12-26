### Changes

- The pages always ask search engines not to list them. A factory that had `TEHAS_SITE_INDEXING=on` is asked not to be listed after the update: every answer of its docs server says `noindex`, `/robots.txt` disallows everything, and `/sitemap.xml` is gone.
- The site counts no visitors: no page loads a script of another site. `tehas analytics`, the factory's own runs, stays as it is.
- The settings `TEHAS_SITE_INDEXING`, `TEHAS_SITE_ANALYTICS_SRC`, `TEHAS_SITE_ANALYTICS_NAME` and `TEHAS_SITE_ANALYTICS_COOKIE` stay valid until 3.0, with any value; they do nothing, and each load of the settings, so each command, says so once. `TEHAS_SITE_CONSOLE` stays.

### Adopter action

- Take the lines of the four settings out of `instance.env` when it suits you. To count visits, do it in the proxy in front of the factory: tehas has nothing in place of the script. A cookie notice that stood for that script alone can go.
- A site that was listed can stay in the results of a search engine for a while, without its text: `/robots.txt` keeps the engine from fetching the pages, so it may not read their `noindex`. If you want it out, ask the search engine to remove the site, in its own tool for site owners.
