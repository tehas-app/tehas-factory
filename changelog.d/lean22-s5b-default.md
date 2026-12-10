### Changes

- A host with nothing set now runs lean: `TEHAS_DRIVER` defaults to lean, so
  an unset value, an empty one, and the word lean all start cycles on the
  lean driver, and an approval record that names no driver runs lean too. A
  line of `TEHAS_DRIVER=classic` is refused when the settings load, as it has
  been since the classic asks were refused, and the dispatcher stops the same
  way before it reads GitHub.
