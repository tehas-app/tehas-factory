// The read of a file of api/, taken in with include! by schema.rs and by the
// tests of console/plugin-manifest.

/// A file of api/, read as JSON.
pub fn api(name: &str) -> Value {
    let file = format!("{}/../../api/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
}
