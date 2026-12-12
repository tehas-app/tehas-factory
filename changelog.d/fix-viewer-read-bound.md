### Changes

- Every read of a plugin context, `Ctx::read` included, now refuses a
  viewer login that is empty, is past 64 characters, or holds a control
  character. `Ctx::read` held the length bound before but read a
  control character, and a serde read held no bound at all: it built a
  viewer from any text. The `viewer.login` rule of the ctx schema says
  the same, and the serialized form is unchanged
  (tehas-app/tehas-factory#4768).
