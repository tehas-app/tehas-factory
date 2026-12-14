//! The persisted operation reader `Operation::new` with a text and a kind
//! bit, and the adapter's own body bytes through `operation_body`, the
//! first byte choosing the reader and the kind beside it (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::graphql_operation(data);
});
