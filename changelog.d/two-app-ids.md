### Changes

- When `instance.env` sets both `TEHAS_GITHUB_APP_ID` and
  `TEHAS_ADAPTER_APP_ID` and they differ, the load says so in one line and
  names the one it uses, the new name. Before, an old number left under the new
  name was taken without a word, and GitHub refused every token. The other
  settings that 2.2 renamed are held the same way.
