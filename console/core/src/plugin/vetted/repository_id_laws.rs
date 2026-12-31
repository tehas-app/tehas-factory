use super::*;
use serde_json::json;

const MAX_ID: &str = "18446744073709551615";
const OVER_ID: &str = "18446744073709551616";
const LONG_ID: &str = "99999999999999999999";
const REPOSITORY: &str = "tehas-app/tehas-plugin-review";

fn signer_document(id: &str) -> String {
    json!({
        "api": 1,
        "signers": [{
            "issuer": "https://token.actions.githubusercontent.com",
            "address": "https://github.com/",
            "repository": {"name": REPOSITORY, "id": id},
            "workflow": "tehas-app/tehas-plugin-review/.github/workflows/vet.yml@refs/heads/main",
            "source_ref": "refs/heads/main",
            "triggers": ["push"],
        }],
    })
    .to_string()
}

fn answer_with_id(id: &str) -> String {
    format!("{{\"id\":{id},\"full_name\":\"{REPOSITORY}\"}}")
}

#[test]
fn the_lists_share_the_u64_bound() {
    assert!(is_numeric_repository_id(MAX_ID));
    for id in [OVER_ID, LONG_ID] {
        assert!(!is_numeric_repository_id(id), "{id}");

        let err = Blessing::from_list(id).expect_err("an id above u64 is refused");
        assert!(
            err.starts_with("the blessed list's line 1 is no numeric repository id:"),
            "{err}"
        );
        assert!(err.contains(id), "{err}");

        let err =
            parse_signers(signer_document(id).as_bytes()).expect_err("an id above u64 is refused");
        assert_eq!(
            err,
            format!("signer 1: the repository id is no numeric repository id: {id}")
        );
    }

    let blessing = Blessing::from_list(MAX_ID).expect("the largest u64 id is listed");
    assert!(blessing.names(MAX_ID));
    let allowed =
        parse_signers(signer_document(MAX_ID).as_bytes()).expect("the largest u64 id is allowed");
    assert_eq!(allowed[0].repository_id, MAX_ID);
}

#[test]
fn a_bad_numeric_answer_id_is_quoted_as_sent() {
    for id in [OVER_ID, "1e9", "1.50"] {
        let err = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(id))
            .expect_err("an id that is not a u64 is refused");
        assert_eq!(
            err,
            format!("the code host's answer's id is no numeric repository id: {id}")
        );
    }

    for id in ["null", "\"123\"", "[123]", "{\"id\":123}"] {
        let err = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(id))
            .expect_err("an id of another JSON type is refused");
        assert_eq!(
            err,
            format!("the code host's answer's id is no numeric repository id: {id}")
        );
    }

    let err = RepositoryAnswer::from_code_host(
        REPOSITORY,
        &format!("{{\"full_name\":\"{REPOSITORY}\"}}"),
    )
    .expect_err("an answer without an id is refused");
    assert_eq!(err, "the code host's answer has no id");

    let answer = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(MAX_ID))
        .expect("the largest u64 id is read");
    assert_eq!(answer.id(), MAX_ID);
}
