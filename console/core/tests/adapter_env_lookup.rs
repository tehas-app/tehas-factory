//! The lookup the callers build over the process's environment, on its
//! own: a socket directory set to bytes that are no text is a set value,
//! and the caller takes the adapter host on it; only an unset variable
//! is direct. The read is `var_os`, so the tell is held where it lives.
//! The test holds the process's environment for its moment, so it stands
//! alone in its own binary; the lib tests never set a variable.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;

#[test]
fn a_socket_directory_of_bytes_that_are_no_text_is_a_set_value() {
    let home = std::env::temp_dir().join(format!("core-ael-{}-home", std::process::id()));
    std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
    std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
    for name in [
        tehas_core::features::ADAPTER_SOCK_VAR,
        tehas_core::features::GH_STUB_VAR,
        tehas_core::features::TEST_VAR,
        "TEHAS_ADAPTER",
    ] {
        std::env::remove_var(name);
    }
    let lookup = |name: &str| tehas_core::features::env_lookup(name);
    // Unset: direct.
    assert!(
        !tehas_core::features::adapter_host_in(&lookup, Some(&home)),
        "unset: direct"
    );
    // Set to bytes that are no text: taken, whatever its bytes.
    std::env::set_var(
        tehas_core::features::ADAPTER_SOCK_VAR,
        OsStr::from_bytes(b"/run/\xff"),
    );
    assert!(
        tehas_core::features::adapter_host_in(&lookup, Some(&home)),
        "set, not UTF-8: taken"
    );
    let _ = std::fs::remove_dir_all(&home);
}
