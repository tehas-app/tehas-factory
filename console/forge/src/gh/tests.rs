use std::ffi::OsStr;

use super::*;

#[test]
fn the_face_is_the_exact_file_name() {
    for name in ["gh", "./gh", "/usr/local/bin/gh"] {
        assert!(is_face(OsStr::new(name)), "{name}");
    }
    for name in ["", "/", "GH", "gh ", "gh.exe", "tehas-gh", "gh/tehas-forge"] {
        assert!(!is_face(OsStr::new(name)), "{name}");
    }
}

#[test]
fn a_line_outside_the_subset_is_one_line() {
    assert_eq!(
        outside(&["api\n\u{1b}x".to_string()]),
        "gh: 'api\\n\\u{1b}x' is not in tehas-forge's gh subset, and nothing was asked. `gh help` lists the lines it takes\n"
    );
}
