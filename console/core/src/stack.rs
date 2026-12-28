//! Work on a stack of a size its caller names. A parser goes one call
//! deeper with each level its text nests, and a stack that runs out ends
//! the whole program: no caller can catch it.

/// Run `f` on a thread with `size` bytes of stack. None: it panicked, or no
/// such thread could be made.
pub fn on<T: Send>(size: usize, f: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|s| {
        let made = std::thread::Builder::new()
            .stack_size(size)
            .spawn_scoped(s, f);
        made.ok()?.join().ok()
    })
}

/// The stack no JavaScript of `len` bytes runs out of, for the fuzz bodies:
/// they call the parser in the fuzzer's own process, which code that nests
/// too deep would end, and no input is left out for its depth. A level
/// takes a byte at least, and with the sanitizer of a fuzz build the parse
/// and the walks take less than 64 KiB for one.
pub fn of_code(len: usize) -> usize {
    (8 << 20) + len.saturating_mul(64 << 10)
}

#[cfg(test)]
mod tests {
    use super::on;

    #[test]
    fn it_gives_the_answer_or_none_of_a_panic() {
        assert_eq!(on(1 << 20, || 7), Some(7));
        assert_eq!(on(1 << 20, || -> u8 { panic!("as asked") }), None);
    }
}
