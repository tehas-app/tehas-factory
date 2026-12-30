//! Where a test cuts a start off between two of its steps, as a kill or a power
//! cut does. Outside the tests of this crate it is nothing.

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn here() {}

#[cfg(test)]
pub(crate) use tests::here;

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::Cell;
    use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

    thread_local!(static LEFT: Cell<Option<usize>> = const { Cell::new(None) });

    struct Cut;

    pub(crate) fn here() {
        match LEFT.get() {
            Some(0) => {
                LEFT.set(None);
                resume_unwind(Box::new(Cut));
            }
            left => LEFT.set(left.map(|n| n - 1)),
        }
    }

    /// Runs `what` and cuts it off at its step `at`: whether it was cut off, and
    /// not at its end before.
    pub(crate) fn off_at(at: usize, what: impl FnOnce()) -> bool {
        LEFT.set(Some(at));
        let ended = catch_unwind(AssertUnwindSafe(what));
        LEFT.set(None);
        match ended {
            Ok(()) => false,
            Err(why) if why.is::<Cut>() => true,
            Err(why) => resume_unwind(why),
        }
    }
}
