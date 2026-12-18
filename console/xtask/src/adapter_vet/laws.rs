//! The checks the vet runs over what it derived: the reach's own laws,
//! the host's own table load, the exact row no route uses, and the
//! corpus laws over every document (tehas-app/tehas-factory#5177). The
//! reach keeps its laws through [`tehas_ports::Reach::check`]; the table
//! and its documents through the same reader the host reads through,
//! [`tehas_core::plugin::dist::read_adapter`], so vetting and the host
//! never hold two rules for one file. The words of the corpus laws come
//! from the entry's own `reach.answers`, never from a table the factory
//! keeps beside them.

use super::derive::Derived;
use tehas_core::plugin::dist;
use tehas_ports::{Answers, Fit, Reach};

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
    out
}

/// An exact row no route of the table uses: a reach that lies idle is
/// refused, for a row is read by the host at the shape it names and no
/// route takes it there.
fn unused_rows(reach: &Reach, adapter: &dist::Adapter) -> Option<String> {
    for row in &reach.exact {
        let used = adapter.routes().routes.iter().any(|r| {
            r.origin == row.origin
                && super::diff::method_word(r.method).is_some_and(|m| m == row.method)
                && r.path.as_deref().is_some_and(|path| {
                    matches!(
                        reach.template(&r.origin, &row.method, path),
                        Ok(Fit::Exact(x)) if std::ptr::eq(x, row)
                    )
                })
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
