//! `tehas read confirm`: a command of the read interface that is still being
//! built. Its name is planned and nothing of it works yet: it stops with 78.

use tehas_core::exit;

pub fn planned(command: &str) -> u8 {
    eprintln!("tehas {command}: read-interface is still being built in this release");
    exit::SETTINGS
}
