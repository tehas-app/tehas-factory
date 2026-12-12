### Changes

- A plugin context read by any path now refuses a viewer login that is
  empty, holds a control character or is past 64 characters, the bound
  reading a ctx already held. A serde read of a `Viewer`, and of a `Ctx`
  outside `Ctx::read`, held no bound at all: it built a viewer from any
  text. Every read now holds one login rule, and the serialized form is
  unchanged (tehas-app/tehas-factory#4768).
