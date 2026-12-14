//! The module name of a wasm.load call: the standing-in row answers its named refusal to every name, never a handle (tehas-app/tehas-factory#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::wasm_load(data);
});
