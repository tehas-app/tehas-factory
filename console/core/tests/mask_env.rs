//! The mask over an environment that holds bytes that are no text. The
//! read of the environment builds its secret list from `vars_os`, so no
//! variable's bytes panic it: a secret-named variable is kept whatever
//! the bytes of its name, the name asked in its lossy form, a value that
//! is no text is hidden in its lossy form, the form any print of it
//! would show, a key that is no text and not secret named is skipped,
//! and an ordinary secret set beside them is hidden as always. The law
//! is of the whole program, not of one call: the mask builds its pattern
//! inside a LazyLock, and a panic
//! there poisons it, so every later mask of the process would panic with
//! it. The test holds the process's environment, so it stands alone in
//! its own binary; the lib tests never set a variable.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

/// One odd value under an ordinary name, one under a secret name, a key
/// that is no text, a secret-named variable whose name is no text, and
/// an ordinary secret beside them: the mask reads all of it, hides what
/// it should and panics on nothing. The sums line of the same environment
/// is asked for too: it reads the environment the same way.
#[test]
fn the_mask_reads_an_environment_of_bytes_that_are_no_text_and_panics_on_nothing() {
    let odd = OsStr::from_bytes(b"abcd\xfff01234567");
    let lossy = odd.to_string_lossy().into_owned();
    std::env::set_var("TEHAS_ODD_NO_TEXT", OsStr::from_bytes(b"/run/\xff"));
    std::env::set_var("TEHAS_ODD_TOKEN", odd);
    std::env::set_var(OsStr::from_bytes(b"TEHAS_ODD_\xffKEY"), "odd-key-value-1");
    std::env::set_var("TEHAS_TEST_TOKEN", "ordinary-secret-8");
    // A secret-named variable whose name is no text: the name is asked
    // in its lossy form, so its ordinary value is a secret the mask
    // holds. The value is no shape another pattern knows: only this
    // one can keep it out of the text.
    std::env::set_var(OsStr::from_bytes(b"ODD_\xffTOKEN"), "amberdawn-91");
    let text = format!("x {lossy} y ordinary-secret-8 z keep amberdawn-91 safe");
    let masked = tehas_core::mask::mask(&text);
    assert!(
        !masked.contains("ordinary-secret-8"),
        "the ordinary secret beside them is hidden: {masked}"
    );
    assert!(
        !masked.contains(&lossy),
        "the value that is no text is hidden in its lossy form: {masked}"
    );
    assert!(
        !masked.contains("amberdawn-91"),
        "the value of a secret-named variable whose name is no text is hidden: {masked}"
    );
    assert!(masked.contains("***"), "both are hidden: {masked}");
    let line = tehas_core::mask::sums_line(&[7u8; 16]);
    assert!(
        !line.contains("ordinary-secret-8"),
        "the sums hold no secret: {line}"
    );
    assert!(
        !line.contains("amberdawn-91"),
        "the sums hold no secret, not that one either: {line}"
    );
}
