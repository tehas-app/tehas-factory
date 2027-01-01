//! api/openapi.yaml as JSON text, by the YAML reader of
//! scripts/api_changes.py, which the release reads the document with.

use std::path::Path;
use std::process::Command;

const READ: &str = "import importlib.util as u, json, sys
s = u.spec_from_file_location('api_changes', sys.argv[1])
m = u.module_from_spec(s)
sys.modules['api_changes'] = m
s.loader.exec_module(m)
print(json.dumps(m.Yaml(open(sys.argv[2], encoding='utf-8').read()).read()))
";

pub fn text() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", READ])
        .arg(root.join("scripts/api_changes.py"))
        .arg(root.join("api/openapi.yaml"))
        .output()
        .expect("python3");
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "api/openapi.yaml: {why}");
    String::from_utf8(out.stdout).expect("api/openapi.yaml as UTF-8")
}
