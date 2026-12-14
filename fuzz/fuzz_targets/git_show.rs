//! The git arguments of a git.show call: no revision is an option and no path leaves the tree; a call the rules stop never reaches the core (tehas-app/tehas-factory#3298).
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    tehas_operator::fuzz::git_show(data);
});
