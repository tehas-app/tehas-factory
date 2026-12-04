#[cfg(test)]
mod tests {
    use super::*;
    use crate::deadline::{FS_CALL, GIT_CALL, MODEL_CALL};
    use crate::limits::MAX_TIME;

    #[test]
    fn a_name_is_its_interface_and_its_function() {
        assert_eq!(
            place("git.head"),
            Some(("tehas:plugin/git@2.0.0".to_string(), "head".to_string()))
        );
        assert_eq!(
            place("git.is-ancestor"),
            Some((
                "tehas:plugin/git@2.0.0".to_string(),
                "is-ancestor".to_string()
            ))
        );
        assert_eq!(
            place("wasm.module.copy-in"),
            Some((
                "tehas:plugin/wasm@2.0.0".to_string(),
                "[method]module.copy-in".to_string()
            ))
        );
        for outside in ["fs.chmod", "git", "head", "", ".", "git.head.x"] {
            assert_eq!(place(outside), None, "{outside}");
        }
    }

    #[test]
    fn a_function_has_its_rows_deadline() {
        assert_eq!(deadline("fs.read"), Some(FS_CALL));
        assert_eq!(deadline("wasm.load"), Some(FS_CALL));
        assert_eq!(deadline("git.log"), Some(GIT_CALL));
        assert_eq!(deadline("model.chat"), Some(MODEL_CALL));
        assert_eq!(deadline("run.module"), Some(MAX_TIME));
        assert_eq!(deadline("wasm.module.call"), Some(MAX_TIME));
        assert_eq!(deadline("log.log"), Some(FS_CALL));
        assert_eq!(deadline("fs.chmod"), None);
        assert_eq!(HOST_CALLS.len(), 22);
    }
}
