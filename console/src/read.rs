//! `tehas read confirm`, `tehas read-cert` and `tehas read-key`: the commands
//! of the read interface, still being built. Their names are planned and
//! nothing of them works yet: each stops with 78.

use tehas_core::exit;

pub fn planned(command: &str) -> u8 {
    eprintln!("tehas {command}: read-interface is still being built in this release");
    exit::SETTINGS
}
