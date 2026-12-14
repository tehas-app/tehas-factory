//! The model request of a model.chat call and the answer it is given: no shape past the caps reads, and no answer past the cap comes back whole (tehas-app/tehas-factory#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::model_chat(data);
});
