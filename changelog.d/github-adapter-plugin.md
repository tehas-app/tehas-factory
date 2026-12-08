### Changes

- This release does not load the GitHub adapter plugin (tehas-app/tehas-plugin-github). The built in GitHub adapter stays the only code host, issues and tickets supplier, and `TEHAS_ADAPTER` stays off: a line that turns it on is still refused. The release candidate after this one pins a release candidate of the plugin and checks in its release gate that the plugin's component fits the adapter world of that release.

### Adopter action

None. Keep `TEHAS_ADAPTER` off, or leave the line out.
