//! The request gate's URL and path builder: `path_ok`, `segment_of`, the
//! fill of a template and the rebuild of one through the gate, the first
//! byte choosing the mode (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::adapter_url(data);
});
