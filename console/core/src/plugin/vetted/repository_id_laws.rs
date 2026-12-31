//! The numeric repository id has one bound in every reader, and a bad
//! answer shows the number the code host sent.

use super::*;
use serde_json::json;

const REPOSITORY: &str = "tehas-app/tehas-plugin-review";
const MAX_ID: &str = "18446744073709551615";
const OVER_ID: &str = "18446744073709551616";
const HUGE_ID: &str = "99999999999999999999";

fn answer_with_id(id: &str) -> String {
    format!("{{\"id\":{id},\"full_name\":\"{REPOSITORY}\"}}")
}

fn signers_with_id(id: &str) -> String {
    json!({
        "api": 1,
        "signers": [{
            "issuer": "https://token.actions.githubusercontent.com",
            "address": "https://github.com/",
            "repository": {"name": "tehas-app/tehas-plugins", "id": id},
            "workflow": "tehas-app/tehas-plugins/.github/workflows/vet.yml@refs/heads/main",
            "source_ref": "refs/heads/main",
            "triggers": ["push"],
        }],
    })
    .to_string()
}

#[test]
fn blessed_list_and_signers_share_the_u64_bound() {
    for id in [OVER_ID, HUGE_ID] {
        let err = Blessing::from_list(id).expect_err("an id above u64 is refused");
        assert!(
            err.starts_with("the blessed list's line 1 is no numeric repository id:"),
            "{err}"
        );
        assert!(err.contains(id), "{err}");

        let err = parse_signers(signers_with_id(id).as_bytes())
            .expect_err("a signer id above u64 is refused");
        assert_eq!(
            err,
            format!("signer 1: the repository id is no numeric repository id: {id}")
        );
    }

    let blessing = Blessing::from_list(MAX_ID).expect("the largest u64 is an id");
    assert!(blessing.names(MAX_ID));
    let allowed = parse_signers(signers_with_id(MAX_ID).as_bytes())
        .expect("the largest u64 signer id is accepted");
    assert_eq!(allowed[0].repository_id, MAX_ID);
}

#[test]
fn a_bad_answer_id_quotes_the_number_as_sent() {
    for id in [OVER_ID, HUGE_ID, "1e9", "1.50", "1e400"] {
        let err = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(id))
            .expect_err("a number that is no repository id is refused");
        assert_eq!(
            err,
            format!("the code host's answer's id is no numeric repository id: {id}")
        );
    }

    let answer = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(MAX_ID))
        .expect("the largest u64 answer id is accepted");
    assert_eq!(answer.id(), MAX_ID);
}

#[test]
fn other_bad_answer_ids_keep_their_refusals() {
    for (id, shown) in [
        ("null", "null"),
        ("\"123\"", "\"123\""),
        ("[123]", "[123]"),
        ("{\"id\":123}", "{\"id\":123}"),
    ] {
        let err = RepositoryAnswer::from_code_host(REPOSITORY, &answer_with_id(id))
            .expect_err("a non-number id is refused");
        assert_eq!(
            err,
            format!("the code host's answer's id is no numeric repository id: {shown}")
        );
    }

    let err = RepositoryAnswer::from_code_host(
        REPOSITORY,
        &format!("{{\"full_name\":\"{REPOSITORY}\"}}"),
    )
    .expect_err("an answer without an id is refused");
    assert_eq!(err, "the code host's answer has no id");
}
