//! The host side of the plugins' world, `tehas:plugin@2.0.0`, written once in
//! `api/wit/plugin.wit` (docs/specs/2026-11-25-plugins-2.0.0-operator.md,
//! part 5). `bindings` is what wasmtime generates from it. The laws of that
//! WIT are in `tests/wit_laws.rs`.

pub mod bindings;
