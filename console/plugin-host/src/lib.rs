//! The host of plugins: the code that reads, vets, starts and serves a
//! plugin. It comes here out of `tehas-core` a module at a time (the core
//! split, tehas-app/tehas-factory#3776); until a module has moved, its
//! callers still find it in core's plugin module.

pub mod fences;
pub mod skill;
