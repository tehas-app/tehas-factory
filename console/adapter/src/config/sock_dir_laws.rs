//! The socket directory's own reading of the environment. An unset value
//! still lets the host derive its directory from its account; a value that
//! is set must be text and must name something beside white space alone.

use std::ffi::OsString;

use super::SOCK_DIR;

/// Read `TEHAS_ADAPTER_SOCK_DIR` as the environment gives it. `None` is
/// unset; a set value is returned as text, or refused by name.
pub(super) fn read(value: Option<OsString>) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.into_string().map_err(|_| {
        format!(
            "{SOCK_DIR} is not readable as text: name the adapter host's socket directory in plain text"
        )
    })?;
    if value.trim().is_empty() {
        return Err(format!(
            "{SOCK_DIR} is set but empty: name the adapter host's socket directory"
        ));
    }
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    use super::*;

    #[test]
    fn unset_is_left_to_the_account_derivation() {
        assert_eq!(read(None), Ok(None));
    }

    #[test]
    fn empty_is_refused_by_name() {
        let why = read(Some(OsString::from(""))).expect_err("empty is not unset");
        assert!(
            why.contains("TEHAS_ADAPTER_SOCK_DIR is set but empty"),
            "{why}"
        );
    }

    #[test]
    fn blank_is_refused_by_name() {
        for value in [" ", "\t", "\r\n", "\u{a0}"] {
            let why = read(Some(OsString::from(value))).expect_err("blank is not unset");
            assert!(
                why.contains("TEHAS_ADAPTER_SOCK_DIR is set but empty"),
                "{why}"
            );
        }
    }

    #[test]
    fn unreadable_is_refused_by_name() {
        let value = OsString::from_vec(vec![0xff, 0xfe]);
        let why = read(Some(value)).expect_err("non UTF-8 is not unset");
        assert!(
            why.contains("TEHAS_ADAPTER_SOCK_DIR is not readable as text"),
            "{why}"
        );
    }

    #[test]
    fn good_value_is_returned_as_text() {
        let value = " /run/tehas/0a1b2c3d/sock ";
        assert_eq!(
            read(Some(OsString::from(value))),
            Ok(Some(value.to_string()))
        );
    }
}
