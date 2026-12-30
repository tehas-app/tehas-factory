### Changes

- A model that a product's `.pi/settings.json` names, and `models.json` does not list, stops neither `tehas setup` nor `tehas update` any more. Pi reads that file only of a project that a person has trusted, so no cycle uses it: `tehas check-product` says so in a `note  model` line in place of a `FAIL`. Where the instance's settings of Pi trust every project (`"defaultProjectTrust": "always"`) a cycle does read it, and both stay as strict as before. The manual said that the product's model wins in a cycle; it no longer does.
