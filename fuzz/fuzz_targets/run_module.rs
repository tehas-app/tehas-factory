//! The entry, argv and env of a run.module call: the standing-in row answers its named refusal to every entry, never an exit (tehas-app/tehas-factory#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::run_module(data);
});
