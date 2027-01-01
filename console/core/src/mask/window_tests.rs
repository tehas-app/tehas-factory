//! A value that has a line end, in a window of lines. Every value here is made up.

use super::{as_masked, lines_of_values, mask_lines, sums, Values};

/// Runs `name` once more as a program of its own whose secret is `value`: the mask reads
/// the environment once for a process.
fn with_secret(name: &str, value: &str) -> bool {
    const VAR: &str = "MADEUP_WINDOW_SECRET";
    if std::env::var(VAR).is_ok_and(|v| v == value) {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("mask::window_tests::{name}")])
        .env(VAR, value)
        .env("HOME", "/nonexistent")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    false
}

/// Each line of such a value is hidden, however short it is.
#[test]
fn a_value_of_short_lines_is_hidden_on_each_of_them() {
    let name = "a_value_of_short_lines_is_hidden_on_each_of_them";
    if !with_secret(name, "ab3\ncd4\nef5\ngh6") {
        return;
    }
    for end in ["", "\r"] {
        let window = [
            "before", "said ab3", "cd4", "ef5", "gh6 end", "cd4", "after",
        ];
        let window = window.map(|line| format!("{line}{end}"));
        let shown = mask_lines(&window).0;
        assert_eq!(shown[1..5], ["***"; 4], "{shown:?}");
        // The same words where the value does not stand are words.
        assert_eq!(shown[0], window[0]);
        assert_eq!(shown[5..], window[5..]);
    }
}

/// A server is given the sums of the values and not the values.
#[test]
fn the_sums_alone_know_the_lines_of_a_value() {
    let value = "ab3\ncd4\nef5\ngh6".to_string();
    let line = sums::line(&as_masked(vec![value]), &[], b"0123456789abcdef");
    let sums = sums::parse(&line).unwrap();
    let window = ["x", "ab3", "cd4", "ef5", "gh6", "ab3", "cd4"].map(String::from);
    let of = |window: &[String]| -> Vec<usize> {
        let found = lines_of_values(&Values::Steps(Vec::new()), Some(&sums), window);
        found.into_iter().collect()
    };
    assert_eq!(of(&window), [1, 2, 3, 4]);
    // A line that was given with line ends in it counts as the one that it is.
    let window = ["a\nb\nc", "ab3", "cd4\nef5", "gh6", "d"].map(String::from);
    assert_eq!(of(&window), [1, 2, 3]);
    assert_eq!(of(&["x\nab3\ncd4\nef5\ngh6".to_string()]), [0]);
}
