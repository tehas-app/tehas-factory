use std::path::PathBuf;

use tehas_adapter_api::sockets::Port;

use super::*;

/// The `port` fields of api/forge/subset.toml's rows of phase 1.
fn subset_fields() -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/forge/subset.toml");
    let text = std::fs::read_to_string(&path).expect("the subset reads");
    let mut fields = Vec::new();
    let mut port_line = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("port = \"") {
            port_line = Some(rest.trim_end_matches('"').to_string());
        }
        if line.trim() == "phase = 1" {
            fields.push(port_line.take().expect("a row's port before its phase"));
        }
    }
    fields
}

/// The words of a field: runs of lower case letters, hyphens and dots.
fn words(field: &str) -> impl Iterator<Item = &str> {
    field
        .split(|c: char| !(c.is_ascii_lowercase() || c == '-' || c == '.'))
        .filter(|w| !w.is_empty())
}

#[test]
fn every_method_the_subsets_first_phase_names_is_on_the_list() {
    let fields = subset_fields();
    assert!(fields.len() > 20, "the subset read too few rows");
    let mut named = 0;
    for field in &fields {
        for (port, method) in words(field).filter_map(|w| w.split_once('.')) {
            let parsed = Port::parse(port).unwrap_or_else(|| panic!("{port} names no port"));
            assert!(
                row_of(parsed, method).is_some(),
                "{port}.{method} is not on the list"
            );
            named += 1;
        }
    }
    assert!(named > 20, "the subset named too few methods");
}

#[test]
fn every_row_is_of_the_subset_or_the_rulings() {
    let fields = subset_fields();
    for row in ROWS {
        // A row is named whole, or as a further word of a field that
        // names a method of its port: `code-host.change, reviews`.
        let port = format!("{}.", row.port.name());
        let named = fields.iter().any(|f| {
            words(f).any(|w| w == format!("{port}{}", row.method))
                || (words(f).any(|w| w.starts_with(&port)) && words(f).any(|w| w == row.method))
        });
        // merge stands beside merge-as under the grant, and propose is a
        // cycle's push, by ruling.
        let ruled = matches!(
            (row.port, row.method),
            (Port::CodeHostWrites, "merge" | "propose")
        );
        assert!(
            named || ruled,
            "{}.{} is on no row",
            row.port.name(),
            row.method
        );
    }
}

#[test]
fn no_row_names_the_board_mint_or_credential_nor_a_handles_open() {
    for row in ROWS {
        assert!(
            !matches!(row.port, Port::Board | Port::Mint | Port::Credential),
            "{:?}",
            row.port
        );
        assert!(!["open", "drop", "edit-comment"].contains(&row.method));
    }
    for port in [Port::Site, Port::Board, Port::Mint, Port::Credential] {
        for method in ["realms", "work-item", "cycle", "app", "mint", "open"] {
            assert_eq!(row_of(port, method), None);
        }
    }
    for port in [Port::CodeHost, Port::CodeHostWrites, Port::BlueprintWrites] {
        for method in [
            "open",
            "drop",
            "edit-comment",
            "tag",
            "close-change",
            "mark-change",
        ] {
            assert_eq!(row_of(port, method), None, "{port:?} {method}");
        }
    }
}

#[test]
fn the_code_hosts_writes_are_the_rulings_and_the_merges_need_the_grant() {
    let writes: Vec<(&str, bool)> = ROWS
        .iter()
        .filter(|r| r.port == Port::CodeHostWrites)
        .map(|r| (r.method, r.grant))
        .collect();
    assert_eq!(
        writes,
        vec![
            ("propose", false),
            ("open-change", false),
            ("edit-change", false),
            ("comment-change", false),
            ("set-draft", false),
            ("merge", true),
            ("merge-as", true),
        ]
    );
    assert!(ROWS
        .iter()
        .filter(|r| r.grant)
        .all(|r| r.port == Port::CodeHostWrites));
}

/// Of the site the project's page alone, and nothing but the two addresses
/// and what a read does not tell is on a row that sends nothing.
#[test]
fn the_addresses_and_what_is_not_told_alone_send_nothing() {
    let unsent: Vec<(Port, &str)> = ROWS
        .iter()
        .filter(|r| !r.sends)
        .map(|r| (r.port, r.method))
        .collect();
    assert_eq!(
        unsent,
        [
            (Port::Blueprints, "untold"),
            (Port::Tickets, "link"),
            (Port::Site, "read-page"),
            (Port::CodeHost, "untold"),
        ]
    );
    let of_site = ROWS.iter().filter(|r| r.port == Port::Site).count();
    assert_eq!(of_site, 1);
    for method in ["page", "meter", "names-in", "project-of", "commit-email"] {
        assert_eq!(row_of(Port::Site, method), None, "{method}");
    }
    for port in [Port::Blueprints, Port::CodeHost, Port::Board] {
        assert_eq!(row_of(port, "link"), None, "{port:?}");
    }
}

#[test]
fn a_write_port_answers_its_read_ports_rows() {
    let change = row_of(Port::CodeHostWrites, "change").expect("a read on the write handle");
    assert_eq!((change.port, change.grant), (Port::CodeHost, false));
    assert!(row_of(Port::BlueprintWrites, "blueprint").is_some());
    assert!(row_of(Port::TicketWrites, "recent").is_some());
    assert_eq!(row_of(Port::CodeHost, "merge"), None);
    assert_eq!(row_of(Port::Blueprints, "comment"), None);
    assert!(streams(Port::CodeHost, "diff"));
    assert!(!streams(Port::CodeHost, "change"));
}

#[test]
fn every_row_is_listed_once() {
    for (i, a) in ROWS.iter().enumerate() {
        for b in &ROWS[i + 1..] {
            assert!(a.port != b.port || a.method != b.method, "{}", a.method);
        }
    }
}
