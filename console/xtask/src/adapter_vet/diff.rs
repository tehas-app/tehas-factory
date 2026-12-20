//! The closed list: what a pass may change and still end in `same`.
//! Everything outside it is wider (tehas-app/tehas-factory#5177). The
//! differences the standing ask covers are the release's own words
//! ([`SAME_FIELDS`]) and added or changed routes that read under a root,
//! send no variable the host filled, and ride no method that writes. A
//! difference of any other field of the entry, of an origin, of where a
//! write's variable comes from, of which methods send a route or how
//! many writes a method holds, of the kit or of anything the tool does
//! not know, is wider, and the reader sees it whole.

use super::derive::Derived;
use tehas_core::plugin::dist;
use tehas_core::plugin::vetted::Entry;
use tehas_ports::{Fit, Reach};

/// The entry fields a pass may change and stay within `same`: the
/// release's own words, and the hashes that follow from a new release.
/// Everything beside them, including the documents and the kit, is
/// wider. `at` stands with them as the release's word; the list's own
/// state is never compared at all.
const SAME_FIELDS: [&str; 6] = [
    "commit",
    "version",
    "dist_sha256",
    "manifest_sha256",
    "routes_sha256",
    "wasm",
];

/// One line of the report: what changed, and whether it lies within the
/// closed list.
#[derive(Debug, PartialEq, Eq)]
pub struct Difference {
    /// `same` when the closed list covers it, `wider` when it does not.
    pub verdict: &'static str,
    /// The tool's own words: what field or file changed. Never a byte
    /// the plugin wrote.
    pub what: String,
    /// The whole difference, plugin text escaped: each line is one the
    /// tool prefixes, so none reads as the last line.
    pub whole: Vec<String>,
}

/// The verdict of one comparison.
#[derive(Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The differences, whole, in the order the tool found them.
    pub lines: Vec<Difference>,
    /// The tool's own last word.
    pub same: bool,
}

impl Verdict {
    /// The last line the tool prints, and the only line of its own.
    pub fn last_line(&self) -> &'static str {
        if self.same {
            "same"
        } else {
            "wider"
        }
    }
}

/// The HTTP method word of a table method.
pub fn method_word(m: Option<dist::routes::Method>) -> Option<&'static str> {
    Some(match m? {
        dist::routes::Method::Get => "GET",
        dist::routes::Method::Post => "POST",
        dist::routes::Method::Patch => "PATCH",
        dist::routes::Method::Put => "PUT",
        dist::routes::Method::Delete => "DELETE",
    })
}

/// Every difference between the entry the list holds and the entry the
/// asset gives, each said whole. The list's own state is not compared:
/// no asset says who made an entry or when. A field named by
/// [`SAME_FIELDS`] changes within `same`; every other difference is
/// wider.
pub fn entry_differences(base: &Entry, now: &Entry) -> Vec<Difference> {
    let mut out = Vec::new();
    for (name, was, now) in super::derive::differences(base, now) {
        let field = name.trim_start_matches("entry.").to_string();
        let same = SAME_FIELDS.contains(&field.as_str());
        out.push(Difference {
            verdict: if same { "same" } else { "wider" },
            what: name,
            whole: super::differ_whole(&was, &now),
        });
    }
    out
}

/// Every difference between the route table and the method rows the
/// base names and the asset carries. `base_routes` and `base_operations`
/// are the base release's own files, read through the same reader; a
/// base the tool cannot read is wider, for nothing on the closed list
/// may be assumed. A difference the closed list covers is a read route,
/// under a root, of no host-filled variable, that joins only methods of
/// no writes.
pub fn table_differences(
    base: &dist::Adapter,
    base_reach: Option<&Reach>,
    now: &Derived,
) -> Vec<Difference> {
    let mut out = Vec::new();
    let reach = now.entry.reach.as_ref();
    let Ok(now_adapter) = dist::read_adapter(&now.routes, now.operations.as_deref(), reach) else {
        return vec![Difference {
            verdict: "wider",
            what: "the table does not read".to_string(),
            whole: Vec::new(),
        }];
    };
    let old = base.routes();
    let table = now_adapter.routes();
    if old.origins != table.origins {
        out.push(Difference {
            verdict: "wider",
            what: "routes.origins".to_string(),
            whole: Vec::new(),
        });
    }
    for r in &old.routes {
        match table.routes.iter().find(|x| x.operation == r.operation) {
            None => out.push(Difference {
                verdict: "wider",
                what: format!("route {} of the table is gone", r.operation),
                whole: Vec::new(),
            }),
            Some(now_route) if now_route != r => {
                // A changed route stands on the list only when both
                // sides are reads under a root that send no host-filled
                // variable.
                if !fits_the_list(base_reach, r)
                    || !fits_the_list(reach, now_route)
                    || methods_of(&table.methods, &r.operation, |m| m.writes != 0)
                    || methods_of(&table.methods, &now_route.operation, |m| m.writes != 0)
                {
                    out.push(Difference {
                        verdict: "wider",
                        what: format!("route {} of the table changed", r.operation),
                        whole: Vec::new(),
                    });
                } else {
                    out.push(Difference {
                        verdict: "same",
                        what: format!("route {} of the table changed", r.operation),
                        whole: Vec::new(),
                    });
                }
            }
            Some(_) => {}
        }
    }
    for r in &table.routes {
        if old.routes.iter().any(|x| x.operation == r.operation) {
            continue;
        }
        if !fits_the_list(reach, r) || methods_of(&table.methods, &r.operation, |m| m.writes != 0) {
            out.push(Difference {
                verdict: "wider",
                what: format!("route {} joins the table", r.operation),
                whole: Vec::new(),
            });
        } else {
            out.push(Difference {
                verdict: "same",
                what: format!("route {} joins the table", r.operation),
                whole: Vec::new(),
            });
        }
    }
    // The method rows: writes and credential are the row's standing, and
    // only a read route joining a method of no writes may change the
    // operations a method names.
    let empty = std::collections::BTreeMap::new();
    let old_methods = old.methods.as_ref().unwrap_or(&empty);
    let now_methods = table.methods.as_ref().unwrap_or(&empty);
    for (name, row) in old_methods {
        match now_methods.get(name) {
            None => out.push(Difference {
                verdict: "wider",
                what: format!("method {name} of the table is gone"),
                whole: Vec::new(),
            }),
            Some(x) => {
                if x.credential != row.credential || x.writes != row.writes {
                    out.push(Difference {
                        verdict: "wider",
                        what: format!("method {name} changed its row"),
                        whole: Vec::new(),
                    });
                }
                for op in &row.operations {
                    if !x.operations.iter().any(|o| o == op) {
                        out.push(Difference {
                            verdict: "wider",
                            what: format!("method {name} leaves route {op}"),
                            whole: Vec::new(),
                        });
                    }
                }
                for op in &x.operations {
                    if row.operations.iter().any(|o| o == op) {
                        continue;
                    }
                    // Only a route that joined the table itself, as a
                    // read of the closed list, may join a method.
                    let joined = table
                        .routes
                        .iter()
                        .any(|r| &r.operation == op && fits_the_list(reach, r));
                    let was_old = old.routes.iter().any(|r| &r.operation == op);
                    if was_old || !joined || x.writes != 0 {
                        out.push(Difference {
                            verdict: "wider",
                            what: format!("method {name} takes route {op}"),
                            whole: Vec::new(),
                        });
                    } else {
                        out.push(Difference {
                            verdict: "same",
                            what: format!("method {name} takes route {op}"),
                            whole: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    for name in now_methods.keys() {
        if !old_methods.contains_key(name) {
            out.push(Difference {
                verdict: "wider",
                what: format!("method {name} joins the table"),
                whole: Vec::new(),
            });
        }
    }
    out
}

/// Whether the route is a read under a root that sends no variable the
/// host filled: the shape the closed list admits without an ask.
fn fits_the_list(reach: Option<&Reach>, r: &dist::routes::Route) -> bool {
    if dist::routes::writes(r) {
        return false;
    }
    // The closed list holds the factory's reads alone: the root's arm
    // answers a deep path by name and asks no credential, so a read of
    // another class under a standing root is a request the list never
    // held, and the one who vets must hear it as wider.
    if dist::class_of(r.credential()) != tehas_ports::Class::Factory {
        return false;
    }
    // A read of the closed list fills nothing new: the component gives
    // its values, and only the instance's own words for the places the
    // root binds stand in for the host. An `argument` or an `intent`
    // variable would carry a person's word into a request the standing
    // ask never saw.
    if r.variables.iter().any(|v| match v.source {
        dist::routes::Source::Adapter => false,
        dist::routes::Source::Instance => !matches!(v.name.as_str(), "owner" | "name" | "repo"),
        _ => true,
    }) {
        return false;
    }
    match (reach, &r.path) {
        (Some(reach), Some(path)) => {
            // The route asks by its own credential: two rows of one
            // place under different credentials stand side by side, and
            // the first of them answers for its class alone
            // (tehas-app/tehas-plugin-github#296).
            matches!(
                reach.template(
                    &r.origin,
                    method_word(r.method).unwrap_or(""),
                    path,
                    dist::class_of(r.credential()),
                ),
                Ok(Fit::Root)
            )
        }
        _ => false,
    }
}

/// Whether any method of the table whose operations name the route
/// breaks the test.
fn methods_of(
    methods: &Option<std::collections::BTreeMap<String, dist::routes::PortMethod>>,
    operation: &str,
    bad: impl Fn(&dist::routes::PortMethod) -> bool,
) -> bool {
    methods
        .as_ref()
        .map(|m| {
            m.iter()
                .any(|(_, row)| row.operations.iter().any(|o| o == operation) && bad(row))
        })
        .unwrap_or(false)
}

/// Fold the differences into one verdict: wider whenever any line is.
pub fn verdict(lines: Vec<Difference>) -> Verdict {
    let same = lines.iter().all(|d| d.verdict == "same");
    Verdict { lines, same }
}
