//! The request and answer header filters: name, value and grant extras
//! through `sent` and `read` (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::adapter_headers(data);
});
