//! The run's log lines: arbitrary bytes read as the lines a run logs, and
//! the kept lines never pass the cap of one field nor the total of the
//! run's output (#3352).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::log_lines(data);
});
