//! The grants' origin reader `Origin::new` and the host name check
//! `dns_name`, over the same bytes (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::adapter_origin(data);
});
