//! The GraphQL attacks the gate refuses before a byte leaves: a
//! document in the body, a batch, an operation the call does not send,
//! variables the adapter filled itself, and a mutation on a read route
//! (spec 10.10; the rows on documents and writes). Already pinned in
//! `adapter-api/tests/graphql_laws.rs`
//! (`a_document_of_two_operations_is_refused`, `a_batched_body_is_
//! refused`, `a_mutation_in_a_read_call_is_refused`); the foreign node
//! ids of answers are pinned in `src/host/answer_tests.rs`
//! (`an_answer_with_one_foreign_node_is_refused_whole`, the
//! `closingIssuesReferences` positions included, the nested closers
//! too). The kit laws here run the request side through the real wire
//! toward the scripted fake, which records every byte: for each of
//! these attacks it must record nothing.

use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Rule};
use tehas_adapter_api::http::grant::{Credential, Kind};
use tehas_adapter_api::http::wire::Decision;
use tehas_adapter_api::http::Begin;

use super::supplier::{attack, fine, A};
use super::Host;
use super::{
    begin, chain, graphql, operation, persisted_route, read_route, search_rule, try_begin, Plan,
};

/// The one query the kit routes: the host fills its single `owner`
/// variable from the instance.
const VIEW: &str = "query View($owner: String!) { repository(owner: $owner) { id } }";

fn kit_chain() -> super::Chain {
    let f = attack(A, vec![fine()]);
    let op = operation("View", Kind::Query, VIEW, &search_rule()).expect("a query operation");
    let mut c = chain(f, Plan::default());
    begin(
        &mut c,
        "tickets.list",
        Credential::None,
        vec![read_route(), persisted_route(op)],
        0,
    );
    c
}

/// The adapter sends no document: a body that carries a `query` field
/// beside the operation name is refused before the wire, and the
/// supplier never wakes.
#[test]
fn a_document_body_is_refused_and_nothing_reaches_the_supplier() {
    let mut c = kit_chain();
    let got = c.gate.request(graphql(
        r#"{"operation":"View","variables":{},"query":"query { viewer { login } }"}"#,
    ));
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Body)));
    assert_eq!(c.last(), Decision::Refused(Rule::Body));
    assert_eq!(c.supplier.accepts(), 0, "the fake read nothing");
}

/// A batched body is refused before the wire.
#[test]
fn a_batched_body_is_refused_and_nothing_reaches_the_supplier() {
    let mut c = kit_chain();
    let got = c
        .gate
        .request(graphql(r#"[{"operation":"View","variables":{}}]"#));
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Body)));
    assert_eq!(c.supplier.accepts(), 0);
}

/// An operation the call does not send is refused whole: the name is
/// the route's, not the adapter's to pick.
#[test]
fn an_operation_the_call_does_not_send_is_refused_before_the_wire() {
    let mut c = kit_chain();
    let got = c
        .gate
        .request(graphql(r#"{"operation":"Other","variables":{}}"#));
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Route)));
    assert_eq!(c.supplier.accepts(), 0);
}

/// The adapter fills no variables: an object of anything under
/// `variables` is refused.
#[test]
fn variables_the_adapter_filled_are_refused_before_the_wire() {
    let mut c = kit_chain();
    let got = c.gate.request(graphql(
        r#"{"operation":"View","variables":{"owner":"evil"}}"#,
    ));
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Body)));
    assert_eq!(c.supplier.accepts(), 0);
    // `variables` left out is no better than filled.
    let got = c.gate.request(graphql(r#"{"operation":"View"}"#));
    assert_eq!(got.map(|_| ()), Err(Error::Refused(Rule::Body)));
    assert_eq!(c.supplier.accepts(), 0);
}

/// A mutation on a read route never begins: the call is refused whole
/// by its own rules, and no request is ever asked.
#[test]
fn a_mutation_on_a_read_route_never_begins() {
    let text =
        "mutation Add($owner: String!) { addStar(input: {subjectId: \"x\"}) { clientMutationId } }";
    let op = operation("Add", Kind::Mutation, text, &search_rule()).expect("a mutation operation");
    let f = attack(A, vec![fine()]);
    let mut c = chain(f, Plan::default());
    assert!(matches!(
        try_begin(
            &mut c,
            "ticket-writes.add_star",
            Credential::None,
            vec![persisted_route(op)],
            0,
        ),
        Err(Begin::Invalid(_))
    ));
    assert_eq!(c.supplier.accepts(), 0, "the call never began");
}

/// A text that defines two operations is no operation: the host makes
/// no route of it, so the attack never reaches a call at all.
#[test]
fn a_two_operation_document_is_no_operation() {
    let text = "query A { a } query B { b }";
    assert!(operation("A", Kind::Query, text, &search_rule()).is_err());
    let f = attack(A, vec![fine()]);
    let mut c = chain(f, Plan::default());
    assert!(matches!(
        try_begin(
            &mut c,
            "tickets.list",
            Credential::None,
            vec![read_route()],
            0,
        ),
        Ok(())
    ));
    assert_eq!(c.supplier.accepts(), 0, "nothing asked, nothing left");
}
