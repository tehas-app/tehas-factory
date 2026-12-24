//! api/forge/commands.txt is the program's own verb table.

use tehas_forge::native::{help, verbs};

use crate::common::read;

#[test]
fn the_list_of_commands_is_the_verb_table() {
    let file = read("api/forge/commands.txt");
    let listed: Vec<&str> = file
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let table: Vec<String> = verbs()
        .iter()
        .map(|v| {
            let flags: String = v.flags.iter().map(|f| format!(" --{}", f.name)).collect();
            format!("{} {}{flags}", v.noun, v.verb)
        })
        .collect();
    assert_eq!(listed, table);
    assert!(table.is_sorted(), "the rows are in order");
    for v in verbs() {
        assert!(
            v.flags.is_sorted_by_key(|f| f.name),
            "{} {}",
            v.noun,
            v.verb
        );
        assert!(v.flags.iter().all(|f| !f.name.starts_with('-')));
        assert!(help().contains(&format!("  {} {}", v.noun, v.verb)));
    }
}
