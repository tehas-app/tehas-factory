//! The manual's three tables of tehas-forge are the program's own, and its
//! list of commands has the lines of the program's help.

use std::collections::BTreeSet;

use tehas_forge::exit::{gh, native, Form, GH, NATIVE};
use tehas_forge::native::help;
use tehas_forge::words::{place, On, Row, ROWS};

use crate::common::{calls, failures, read};

fn statuses(table: &[(u8, &str)]) -> String {
    let rows: String = table
        .iter()
        .map(|(code, when)| format!("| {code} | {when} |\n"))
        .collect();
    format!("| Status | When |\n| --- | --- |\n{rows}")
}

fn on(row: &Row) -> String {
    match row.on {
        On::Any => "any".to_string(),
        On::Reads => "a read".to_string(),
        On::Writes => "a write".to_string(),
        On::Methods(port, methods) => {
            let named: Vec<String> = methods
                .iter()
                .map(|m| format!("`{}.{m}`", port.name()))
                .collect();
            named.join(", ")
        }
    }
}

fn words() -> String {
    // The statuses each row's ends have, in both faces.
    let mut codes = vec![(BTreeSet::new(), BTreeSet::new()); ROWS.len()];
    for call in calls() {
        for end in failures() {
            let row = &mut codes[place(&call, &end).unwrap()];
            row.0.insert(native(&end, call.kind()));
            row.1.insert(gh(&end, call.kind()));
        }
    }
    let list = |codes: &BTreeSet<u8>| {
        let codes: Vec<String> = codes.iter().map(u8::to_string).collect();
        codes.join(", ")
    };
    let mut out =
        "| Call | Form | End | Words | Own | As gh |\n| --- | --- | --- | --- | --- | --- |\n"
            .to_string();
    for (row, (own, compatible)) in ROWS.iter().zip(&codes) {
        let form = match row.form {
            None => "either",
            Some(Form::Frame) => "frame",
            Some(Form::Typed) => "typed",
        };
        let what: Vec<String> = row.what.iter().map(|w| format!("`{w}`")).collect();
        let what = if what.is_empty() {
            "every other".to_string()
        } else {
            what.join(", ")
        };
        out += &format!(
            "| {} | {form} | {what} | {} | {} | {} |\n",
            on(row),
            row.words,
            list(own),
            list(compatible)
        );
    }
    out
}

#[test]
fn the_manual_has_the_programs_own_tables() {
    let page = read("host/docs/tools-adapter.md");
    let missing: Vec<String> = [statuses(NATIVE), statuses(GH), words()]
        .into_iter()
        .filter(|table| !page.contains(&format!("\n\n{table}\n")))
        .collect();
    assert!(
        missing.is_empty(),
        "host/docs/tools-adapter.md has no such table:\n{}",
        missing.join("\n")
    );
}

#[test]
fn the_manual_lists_the_commands_as_the_help_does() {
    let page = read("host/docs/tools-adapter.md");
    let (_, table) = page
        .split_once("| Command | What it asks |\n| --- | --- |\n")
        .unwrap();
    let listed: Vec<String> = table
        .lines()
        .take_while(|l| l.starts_with("| `"))
        .map(|l| l[3..].split_once("` | ").unwrap().0.replace("\\|", "|"))
        .collect();
    let help = help();
    let (_, commands) = help.split_once("Commands:\n").unwrap();
    let (commands, _) = commands.split_once("\n\n").unwrap();
    let helped: Vec<&str> = commands
        .lines()
        .filter(|l| !l.starts_with("      "))
        .map(str::trim)
        .collect();
    assert_eq!(listed, helped);
}
