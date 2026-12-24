//! The checks the vet runs over what it derived: the reach's own laws,
//! the host's own table load, the exact row no route uses, and the
//! corpus laws over every document (tehas-app/tehas-factory#5177). The
//! reach keeps its laws through [`tehas_ports::Reach::check`]; the table
//! and its documents through the host's own load,
//! [`tehas_adapter::host::refuses_table`], so vetting and the host
//! never hold two rules for one file. The words of the corpus laws come
//! from the entry's own `reach.answers`, never from a table the factory
//! keeps beside them.

use super::derive::Derived;
use tehas_core::plugin::dist;
use tehas_ports::{Answers, Reach};

/// Every refusal of the derived entry, said whole. An empty list means
/// the entry stands: the reach keeps its laws, the table loads inside it,
/// every exact row is a route some call sends, and every document of the
/// corpus keeps the corpus laws.
pub fn check(derived: &Derived) -> Vec<String> {
    let reach = derived.entry.reach.as_ref();
    let adapter = match dist::read_adapter(&derived.routes, derived.operations.as_deref(), reach) {
        Ok(a) => a,
        Err(why) => return vec![format!("the table is refused: {why}")],
    };
    let Some(reach) = reach else {
        // No reach: the host loads no table and sends nothing. The
        // package still has to read as the host reads it, with nothing
        // fitted inside, and that is all the load above asked.
        return Vec::new();
    };
    if let Err(why) = reach.check() {
        // Say it once, from the reach: the load above would refuse the
        // whole table for the same broken law.
        return vec![format!("the reach is refused: {why}")];
    }
    let mut out = Vec::new();
    if let Some(why) = unused_rows(reach, &adapter) {
        out.push(why);
    }
    if let Some(answers) = &reach.answers {
        out.extend(corpus(derived, reach, answers, &adapter));
    }
    if let Some(why) = tehas_adapter::host::refuses_table(
        &derived.routes,
        derived.operations.as_deref(),
        &derived.entry,
    ) {
        out.push(format!("the host refuses the table: {why}"));
    }
    out
}

/// One line for each list a question sends whose longest value the table
/// does not say: it names no fixed words for it, so the size of the
/// question counted the list as null and a long one may still go past the
/// host's cap. No refusal: the reader of the entry is told.
pub fn unmeasured(derived: &Derived) -> Vec<String> {
    let reach = derived.entry.reach.as_ref();
    let read = dist::read_adapter(&derived.routes, derived.operations.as_deref(), reach);
    let Ok(adapter) = read else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in &adapter.routes().routes {
        for v in &r.variables {
            if r.kind == dist::routes::RouteKind::Graphql
                && v.ty.starts_with("list(")
                && v.words.is_empty()
            {
                out.push(format!(
                    "not measured: {}: the list {} has no longest value and counted as null",
                    super::escaped(&r.operation),
                    super::escaped(&v.name)
                ));
            }
        }
    }
    out
}

/// One line for each set of answer words the running host holds otherwise
/// than the entry, whose words the laws of the documents read by. No
/// refusal: the two may differ in a word no document asks, and the reader
/// of the entry is told which.
pub fn answers_otherwise(derived: &Derived) -> Vec<String> {
    let reach = derived.entry.reach.as_ref();
    let Some(answers) = reach.and_then(|r| r.answers.as_ref()) else {
        return Vec::new();
    };
    let lines = tehas_adapter::host::answers_otherwise(answers);
    lines.iter().map(|l| super::escaped(l)).collect()
}

/// An exact row no route of the table uses: a reach that lies idle is
/// refused, for a row is read by the host at the shape it names and no
/// route takes it there. Two laws, one each way. A row the credential
/// ports answer alone — every method a credentials method — is decided
/// at the place, on the verb and on the credential the route itself
/// wears: the published tables name no credentials method in their
/// methods, so a shared method could never be found there. Every other
/// row is used where some method of it lists the operation of the
/// route at its place, the credential of the row equals the credential
/// the route itself wears, and that credential is either the method's
/// own or none: a row may give less than its method, never more or
/// other than its method and its place. A row that wears the person is
/// decided by one arm alone: the route at the place wears person, a
/// method of the row lists the route's operation, and the method is one
/// the host serves to a person's handle, its own list and never a
/// second one.
fn unused_rows(reach: &Reach, adapter: &dist::Adapter) -> Option<String> {
    let table = adapter.routes();
    for row in &reach.exact {
        // The reach's own word for the credential ports (reach.rs): a
        // port named `credentials.*`.
        let ports_only =
            !row.methods.is_empty() && row.methods.iter().all(|m| m.starts_with("credentials."));
        let used = table.routes.iter().any(|r| {
            r.origin == row.origin
                && super::diff::method_word(r.method).is_some_and(|m| m == row.method)
                && r.path
                    .as_deref()
                    .is_some_and(|path| of_one_place(&row.path, path))
                && if ports_only {
                    // Place, verb and credential decide, the credential
                    // read from the route's own word: the row stands
                    // where a route of its credential stands.
                    r.credential() == credential_of(row.credential)
                } else if row.credential == tehas_ports::Class::Person {
                    // The one arm of the person rows: the route at the
                    // place wears person, a method of the row lists the
                    // route's operation, and the host's own list serves
                    // that method to a person's handle, never a second
                    // list. The credential the method carries says how
                    // the table answers it, never whether a person may
                    // ask it: the host list says that alone.
                    r.credential() == dist::routes::Credential::Person
                        && row.methods.iter().any(|m| {
                            let (port, method) = m.split_once('.').unwrap_or((m, ""));
                            table
                                .methods
                                .as_ref()
                                .and_then(|ms| ms.get(m))
                                .is_some_and(|p| p.operations.iter().any(|o| o == &r.operation))
                                && tehas_adapter_api::lend::serves_person(port, method)
                        })
                } else {
                    // The row, the route and a method between them:
                    // some name of the row lists the route's operation
                    // in the table's methods, the row wears the very
                    // credential the route itself wears, and that
                    // credential is either the method's own or none —
                    // a row may give less than its method, never more
                    // or other than its method and its place.
                    row.methods.iter().any(|m| {
                        table
                            .methods
                            .as_ref()
                            .and_then(|ms| ms.get(m))
                            .is_some_and(|p| {
                                credential_of(row.credential) == r.credential()
                                    && (row.credential == tehas_ports::Class::None
                                        || credential_of(row.credential) == p.credential)
                                    && p.operations.iter().any(|o| o == &r.operation)
                            })
                    })
                }
        });
        if !used {
            return Some(format!(
                "{} {} of the reach is used by no route of the table",
                row.method, row.path
            ));
        }
    }
    None
}

/// Whether `route_path` runs at the place of `row_path`: the same
/// number of segments, each pair equal or both a variable in braces.
/// Two templates of one place answer each other as whole shapes; the
/// first row a path binds is one row's answer to a call, not a route's
/// answer to a row.
fn of_one_place(row_path: &str, route_path: &str) -> bool {
    let (row, route) = (segments(row_path), segments(route_path));
    row.len() == route.len()
        && row
            .iter()
            .zip(route.iter())
            .all(|(x, y)| x == y || (is_variable(x) && is_variable(y)))
}

/// The segments of a path, split on its slashes.
fn segments(path: &str) -> Vec<&str> {
    path.split('/').collect()
}

/// Whether a segment is a variable: a word in braces.
fn is_variable(segment: &str) -> bool {
    segment.starts_with('{') && segment.ends_with('}') && segment.len() > 2
}

/// The credential a port method gives its calls, word for word of the
/// credential the reach's row wears.
fn credential_of(class: tehas_ports::Class) -> dist::routes::Credential {
    match class {
        tehas_ports::Class::Factory => dist::routes::Credential::Factory,
        tehas_ports::Class::Person => dist::routes::Credential::Person,
        tehas_ports::Class::None => dist::routes::Credential::None,
        tehas_ports::Class::App => dist::routes::Credential::App,
        tehas_ports::Class::Taken => dist::routes::Credential::Taken,
    }
}

/// The corpus laws over every document the package carries, with the
/// words of the entry's answers and the variables the operation's route
/// fills from the instance. A document that does not read, a name the
/// file and the text disagree on, or a law that breaks is said whole.
fn corpus(
    derived: &Derived,
    reach: &Reach,
    answers: &Answers,
    adapter: &dist::Adapter,
) -> Vec<String> {
    let mut out = Vec::new();
    let Some(bytes) = &derived.operations else {
        return vec!["the reach persists and the package carries no documents".to_string()];
    };
    let Ok(read) = dist::operations::read(bytes) else {
        return vec!["the documents do not read".to_string()];
    };
    let table = adapter.routes();
    for op in &read.operations {
        let doc = match dist::documents::parse(&op.text) {
            Ok(d) => d,
            Err(why) => {
                out.push(format!("{}: {why}", op.name));
                continue;
            }
        };
        if doc.name != op.name {
            out.push(format!("{}: names itself {}", op.name, doc.name));
        }
        let instance: Vec<String> = table
            .routes
            .iter()
            .filter(|r| r.operation == op.name)
            .flat_map(|r| r.variables.iter())
            .filter(|v| v.source == dist::routes::Source::Instance)
            .map(|v| v.name.clone())
            .collect();
        for why in dist::documents::laws(&doc, answers, reach.search.as_ref(), &instance) {
            out.push(why);
        }
    }
    // A route that names an operation the file does not carry was
    // refused by the load already, which pairs the two; the reverse, a
    // document no route names, is one the host would never send.
    for op in &read.operations {
        if !table.routes.iter().any(|r| r.operation == op.name) {
            out.push(format!(
                "{}: an operation no route of the table names",
                op.name
            ));
        }
    }
    out
}
