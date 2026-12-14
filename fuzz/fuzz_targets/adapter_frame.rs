//! The wire profile, version 1: `frame::decode`, a stream of frames
//! through `Connection::take` and `Calls`, and a frame's body through the
//! typed reader, the first byte choosing the mode (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_adapter_api::fuzz::adapter_frame(data);
});
