### Changes

- The site has one design. The pixel design is gone, with its theme file, its drawing of the factory and its share card; a factory that set `TEHAS_DESIGN=pixel` is drawn in the standard design, `beesknees26`, after the update. The setting `TEHAS_DESIGN` stays valid until 3.0, with any value; it does nothing, and each load of the settings, so each command, says so once.

### Adopter action

- Take the line of `TEHAS_DESIGN` out of `instance.env` when it suits you. A page of your own that names `/fun/theme-pixel.css`, `/fun/factory.svg` or `/fun/share.png` names `/fun/theme-beesknees26.css`, `/fun/favicon.svg` or `/fun/share-logo.png` instead.
