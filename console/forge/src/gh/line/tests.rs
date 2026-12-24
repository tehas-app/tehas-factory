use std::collections::BTreeSet;

use super::*;

const ROW: Line = Line {
    id: "row",
    words: &["a", "b"],
    about: true,
    flags: &[
        Flag::must("--one"),
        Flag {
            many: true,
            ..Flag::with("-f")
        },
        Flag {
            value: false,
            ..Flag::with("--bare")
        },
    ],
    read: None,
};

#[test]
fn a_row_takes_its_words_and_flags_alone() {
    let given = ROW
        .given(&["-f", "x=1", "--one=1", "7", "--bare", "-f", "--one"])
        .expect("taken");
    assert_eq!(given.about, "7");
    assert_eq!(given.value("--one"), Some("1"));
    assert_eq!(given.value("--bare"), Some(""));
    assert_eq!(given.value("-f"), Some("x=1"));
    assert_eq!(given.flags.iter().filter(|(n, _)| *n == "-f").count(), 2);
    for wrong in [
        &["7"][..],
        &["--one", "1"],
        &["7", "--one"],
        &["7", "--one", "1", "--one", "2"],
        &["7", "8", "--one", "1"],
        &["7", "--one", "1", "--bare=x"],
        &["7", "--one", "1", "--on", "2"],
        &["7", "--one", "1", "-f=2"],
        &["7", "--one", "1", "--"],
        &["7", "--one", "1", "-"],
    ] {
        assert!(ROW.given(wrong).is_none(), "{wrong:?}");
    }
}

#[test]
fn a_number_is_digits_alone_and_a_limit_is_not_0() {
    for (said, number) in [("7", Some(7)), ("+7", None), ("#7", None), ("", None)] {
        assert_eq!(digits(said), number, "{said}");
    }
    let limit = |n| {
        let flags = vec![("--limit", n)];
        Given { about: "", flags }.limit().map(|n| n.get())
    };
    assert_eq!(limit("100"), Some(100));
    assert_eq!(
        (limit("0"), limit("-1"), limit("4294967296")),
        (None, None, None)
    );
}

#[test]
fn a_field_that_is_not_known_takes_the_line_out_of_the_row() {
    let fields = |said| {
        let flags = vec![("--json", said)];
        Given { about: "", flags }.fields(&["a", "b"])
    };
    assert_eq!(fields("b,a"), Some(vec!["b", "a"]));
    for said in ["", "a,", "a,c", "a, b", "A"] {
        assert_eq!(fields(said), None, "{said:?}");
    }
}

/// Each command of api/commands.txt that is a container's, with its flags,
/// is what the rows take.
#[test]
fn the_rows_take_the_flags_of_the_list_of_commands() {
    let list = include_str!("../../../../../api/commands.txt");
    let mut listed = BTreeMap::<String, BTreeSet<&str>>::new();
    for line in list.lines().filter_map(|l| l.strip_prefix("gh ")) {
        let words = line.split(' ').filter(|w| !w.starts_with("building="));
        let (flags, name): (Vec<_>, Vec<_>) = words.partition(|w| w.starts_with('-'));
        listed.insert(name.join(" "), flags.into_iter().collect());
    }
    let mut taken = BTreeMap::<String, BTreeSet<&str>>::new();
    for row in crate::gh::rows().filter(|row| row.served()) {
        let words = row.words.iter().copied();
        let (flags, name): (Vec<_>, Vec<_>) = words.partition(|w| w.starts_with('-'));
        let all = taken.entry(name.join(" ")).or_default();
        all.extend(flags);
        all.extend(
            row.flags
                .iter()
                .flat_map(|f| [Some(f.name), f.also])
                .flatten(),
        );
    }
    assert_eq!(taken, listed);
}
