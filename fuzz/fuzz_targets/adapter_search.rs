//! The search rule `one_repository`: a search string and a repository's
//! name, split at NUL (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::adapter_search(data);
});
