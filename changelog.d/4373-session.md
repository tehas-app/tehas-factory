### Changes

- A manual session (`tehas dev`) works again on an instance that names
  an upstream: it no longer stops with "GH_TOKEN is not set" after the
  session's token was minted through the upstream. `tehas dev` and
  `tehas plan` now take their session's token pair through one owner,
  which asks the App nothing when an upstream is named (#4373).
