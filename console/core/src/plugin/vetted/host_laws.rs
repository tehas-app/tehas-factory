//! The hosts of `api/plugins-hosts` and of `api/plugins-signers` follow one
//! rule: each case goes through both readers.
use super::parse_signers;
use crate::plugin::schema::api;
use serde_json::json;

/// Whether the reader of the hosts takes `host`, in the place of the one
/// that the shipped file names.
fn hosts_accepts(host: &str) -> bool {
    let shipped = api("plugins-hosts").to_string();
    let named = json!("github.com").to_string();
    assert_eq!(shipped.matches(&named).count(), 1, "{shipped}");
    let document = shipped.replace(&named, &json!(host).to_string());
    tehas_plugin_manifest::hosts::parse(document.as_bytes()).is_ok()
}

fn signers_result(host: &str) -> Result<(), String> {
    let document = json!({
        "api": 1,
        "signers": [{
            "issuer": "https://token.actions.githubusercontent.com",
            "address": format!("https://{host}/"),
            "repository": {"name": "tehas-app/tehas-plugins", "id": "1468331042"},
            "workflow": "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main",
            "source_ref": "refs/heads/main",
            "triggers": ["push"],
        }],
    });
    parse_signers(document.to_string().as_bytes()).map(|_| ())
}

#[test]
fn both_readers_answer_the_same_host_rule() {
    let label63 = "a".repeat(63);
    let label64 = "a".repeat(64);
    let cases = [
        ("github.com".to_string(), true),
        (format!("{label63}.example"), true),
        (format!("{label64}.example"), false),
        ("-made.example".to_string(), false),
        ("made-.example".to_string(), false),
        ("made.1".to_string(), false),
        ("made".to_string(), false),
        ("made.example.".to_string(), false),
        ("Made.example".to_string(), false),
    ];

    for (host, expected) in cases {
        assert_eq!(hosts_accepts(&host), expected, "hosts reader: {host}");
        assert_eq!(
            signers_result(&host).is_ok(),
            expected,
            "signers reader: {host}"
        );
        assert_eq!(
            hosts_accepts(&host),
            signers_result(&host).is_ok(),
            "the readers disagree about {host}"
        );
    }

    let too_long = format!("{label64}.example");
    let error = signers_result(&too_long).expect_err("a 64-character label is refused");
    assert!(
        error.contains("the address is not one https address of one host ending with a slash"),
        "{error}"
    );
    assert!(signers_result(&format!("{label63}.example")).is_ok());
}
