use super::*;

/// Every row of the real table is read, and takes the line that its own shape
/// makes: a row that is written in a way this does not read is found here, and
/// not at a release.
#[test]
fn each_row_of_the_table_is_read_and_takes_its_own_line() {
    let table = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(TABLE);
    let rows = table::rows(&std::fs::read_to_string(table).unwrap()).unwrap();
    assert!(rows.len() >= 28, "{}", rows.len());
    let said = |line: &str| lines::Said {
        line: 1,
        words: line
            .split(' ')
            .map(|w| w.replace("{}", &HOLE.to_string()))
            .collect(),
        run: false,
        spread: false,
    };
    let row = |line: &str| match judge(&rows, &said(line), &|_| Ok((10, String::new()))).unwrap() {
        Judged::Known(of) => of
            .iter()
            .map(|n| rows[*n].id.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        Judged::InPart(_) => "in part".to_string(),
        Judged::Unknown(_) => "none".to_string(),
    };
    for (line, id) in [
        ("issue view {}", "issue-view"),
        ("issue view {} --json comments", "issue-view-comments"),
        (
            "issue list --search {} --limit {} --json title",
            "issue-list-search",
        ),
        ("issue list --limit 5 --json title", "issue-list"),
        ("{} edit {} --add-label {}", "issue-edit pr-edit"),
        ("pr view --json number", "pr-view-current"),
        ("pr view {} --json state --jq .state", "pr-view"),
        (
            "pr merge {} --squash --delete-branch --match-head-commit {}",
            "pr-merge",
        ),
        ("api repos/{}/{} --jq .private", "api-repo-private"),
        ("api /repos/{}/{}/actions/runs/{}", "api-actions-run"),
        ("--version", "version"),
        // One flag the row has to have, one it does not have, one value more.
        ("pr merge {} --squash --delete-branch", "none"),
        ("issue view {} --web", "none"),
        (
            "run list --branch {} --limit 9 --json status,conclusion,databaseId,url",
            "none",
        ),
        ("api repos/{}/{}/branches/{}", "none"),
        ("api {}", "none"),
    ] {
        assert_eq!(row(line), id, "{line}");
    }
}
