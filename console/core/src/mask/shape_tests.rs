//! A secret that has the home of the account in it is hidden too where a console
//! file names that home in its shape. Every value here is made up.

use super::{build, held_values, mask_by, secret_list_of, summed, sums};
use crate::served::Folders;
use std::path::Path;

const HOME: &str = "/home/account";

fn folders() -> Folders {
    Folders::of(Path::new("/home/account/tehas"), Some(Path::new(HOME)))
}

/// `text`, a line or more of a console file, as the readers of a log give it: with
/// the value as text, and as sums, as the MCP server has it.
fn read(value: &str, text: &str) -> [String; 2] {
    read_as("MADEUP_SECRET", value, text)
}

/// The same for a value of the setting `name`.
fn read_as(name: &str, value: &str, text: &str) -> [String; 2] {
    let held = |value: Option<&str>| {
        let vars = value.map(|v| (name.to_string(), v.to_string()));
        secret_list_of(vars.into_iter(), &[], &folders())
    };
    let values = |value| {
        let held = held(value);
        held_values(&held.both(), &held.all_forms(), &build)
    };
    let sums = sums::parse(&summed(held(Some(value)), &[6; 16])).expect("the value is taken");
    [
        mask_by(&values(Some(value)), None, text, true),
        mask_by(&values(None), Some(&sums), text, true),
    ]
}

/// The harm: a secret that was set after the cycle began stands open in the answer,
/// for the file has the folder in it in another form.
#[test]
fn a_secret_with_the_home_in_it_is_hidden_in_a_console_file() {
    for value in [
        "/home/account/keys/Hn4sPd8XcB3j",
        "file:///home/account/keys/Hn4sPd8XcB3j",
        "/home/account/tehas/keys/Hn4sPd8XcB3j",
        "account/keys/Hn4sPd8XcB3j",
        "one-9021/home/account/Hn4sPd8XcB3j",
        // Its slashes escaped, and in a JSON text in another one.
        r"\/home\/account\/keys\/Hn4sPd8XcB3j",
        r"home\/account\/keys\/Hn4sPd8XcB3j",
        r"account\/keys\/Hn4sPd8XcB3j",
        r"\/account\/tehas\/keys\/Hn4sPd8XcB3j",
        r"home\\/account\\/keys\\/Hn4sPd8XcB3j",
    ] {
        let written = folders().in_shape(&format!("uses {}", at_home(value)));
        for got in read(value, &written) {
            assert!(!got.contains("Hn4sPd8XcB3j"), "{value}: {written}: {got}");
            assert!(got.starts_with("uses "), "{got}");
        }
        // And where it stands as it is.
        for got in read(value, &format!("uses {value}.")) {
            assert_eq!(got, "uses ***.", "{value}");
        }
    }
}

/// The text around a value that begins inside the name of the home.
fn at_home(value: &str) -> String {
    let slash = match value.find('/') {
        Some(at) => value[..=at].trim_start_matches(|c| c != '\\' && c != '/'),
        None => "/",
    };
    let front = value.trim_start_matches(['\\', '/']);
    if front.starts_with("account") {
        let own = if front.len() < value.len() { "" } else { slash };
        format!("{slash}home{own}{value}")
    } else if front.starts_with("home") && front.len() == value.len() {
        format!("{slash}{value}")
    } else {
        value.to_string()
    }
}

/// The harm: a short secret below the home stands open in a served file, for the home is
/// one sign there and the rest is shorter than the shortest value that the mask holds.
#[test]
fn a_secret_that_is_short_without_its_home_is_hidden_too() {
    for value in [
        "/home/account/ab12",
        "account/ab12",
        "/home/account/tehas/z9",
    ] {
        let text = format!("uses {}.", at_home(value));
        for written in [folders().hidden(&text), folders().in_shape(&text)] {
            for got in read(value, &written) {
                assert!(got.starts_with("uses ") && got.ends_with("***."), "{got}");
            }
        }
    }
    // The bound is asked of the value: a short one has no form.
    let vars = std::iter::once(("MADEUP_SECRET".to_string(), "nt/ab12".to_string()));
    assert!(secret_list_of(vars, &[], &folders()).in_files.is_empty());
}

/// The forms of a secret in the served files come behind the secrets themselves.
#[test]
fn a_form_takes_nothing_of_another_secret() {
    let rest = "Hn4sPd8XcB3j";
    for (one, other) in [
        ("/home/account/k/app", "app-Hn4sPd8XcB3j"),
        ("/home/account/k/app", "k/app-Hn4sPd8XcB3j"),
        ("/home/account/tehas/k", "k/app-Hn4sPd8XcB3j"),
        ("account/k/app-1", "app-1/Hn4sPd8XcB3j"),
    ] {
        let vars = || {
            let named = [("A_SECRET", one), ("B_SECRET", other)];
            (named.into_iter()).map(|(name, value)| (name.to_string(), value.to_string()))
        };
        let held = secret_list_of(vars(), &[], &folders());
        let values = held_values(&held.both(), &held.all_forms(), &build);
        let none = secret_list_of(std::iter::empty(), &[], &folders());
        let none = held_values(&none.both(), &none.all_forms(), &build);
        let sums = sums::parse(&summed(held, &[6; 16])).expect("the values are taken");
        let at = (0..one.len())
            .find(|at| other.starts_with(&one[*at..]))
            .unwrap();
        let text = format!(
            "cat {}{other} b",
            &at_home(one)[..at_home(one).len() - one.len() + at]
        );
        // As the served files have it.
        for written in [folders().hidden(&text), folders().in_shape(&text)] {
            for got in [
                mask_by(&values, None, &written, true),
                mask_by(&none, Some(&sums), &written, true),
            ] {
                assert!(!got.contains(rest), "{one} and {other}: {written}: {got}");
            }
        }
    }
}

#[test]
fn each_line_of_such_a_secret_is_hidden_by_itself() {
    let value = "first-line-4417\n/home/account/keys/Hn4sPd8XcB3j\nlast-line-1183";
    let written = folders().in_shape("a\n/home/account/keys/Hn4sPd8XcB3j\nb");
    for got in read(value, &written) {
        assert_eq!(got, "a\n***\nb");
    }
}

/// The harm: a form was held beside the one that a file has, and not that form in the
/// file's writing. For every form of a value that the mask holds, the value itself, its
/// lines and its line ends as JSON writes them, the forms of the served files are held.
#[test]
fn every_form_that_is_held_is_held_as_the_files_have_it() {
    let one = "MADEUP_SECRET";
    let values = [
        (one, "/home/account/keys/Hn4sPd8XcB3j"),
        (one, "one \"q\"\n/home/account/keys/Hn4s\\Pd8X\nend"),
        (
            one,
            "one \"q\"\r\n/home/account/tehas/k/Hn4sPd8XcB3j\r\nend",
        ),
        (one, "a\r/home/account/keys/Hn4sPd8XcB3j\rb"),
        (one, "account/keys/Hn4sPd8XcB3j\nshort"),
        (one, "/home/account/ab12"),
        (one, "ends-9021/home/account"),
        ("MADEUP_KEYS", "first-4417 /home/account/keys/Hn4sPd8XcB3j"),
    ];
    let mut hidden = 0;
    for (name, value) in values {
        let vars = std::iter::once((name.to_string(), value.to_string()));
        let held = secret_list_of(vars, &[], &folders());
        let all = [held.both(), held.all_forms()].concat();
        let mut seen = 0;
        for form in held.both().iter().chain(&held.forms) {
            for (how, written) in [
                ("shape", folders().in_shape(form)),
                ("~", folders().hidden(form)),
            ] {
                seen += usize::from(written != *form);
                assert!(
                    all.contains(&written),
                    "a served file shows {written:?}, the {how} of {form:?}: no mask holds it"
                );
            }
        }
        assert!(
            seen >= 2 || value.starts_with("account"),
            "{value:?}: {seen}"
        );
        // In a JSON string, as a tool prints it, by the console's file and by the JSON
        // files, as text and as sums: what is hidden with the home as it is, is hidden
        // with the home as the files have it.
        let text = serde_json::json!({"said": at_home(value)}).to_string();
        for (written, bare) in [folders().in_shape(&text), folders().hidden(&text)]
            .iter()
            .flat_map(|written| {
                let bare = read_as(name, value, &text);
                read_as(name, value, written).into_iter().zip(bare)
            })
        {
            for piece in ["Hn4s", "end", "one ", "short", "ab12", "9021", "4417"] {
                let is_kept = bare.contains(piece) || !written.contains(piece);
                assert!(is_kept, "{value:?}: {bare}: {written}");
            }
            hidden += usize::from(text.contains("Hn4s") && !bare.contains("Hn4s"));
        }
    }
    assert!(
        hidden >= 4 * 4,
        "the mask without the files hides only {hidden}"
    );
}

/// The forms of the files come last where the sums have room for no more.
#[test]
fn a_form_of_a_file_takes_no_place_of_another_form() {
    let of = |n: usize| {
        let value = |i: usize| {
            format!("first-{i:04}-\"x\"\n/home/account/keys/{i:04}-Hn4sPd8\nlast-{i:04}-x")
        };
        (0..n).map(value).collect::<Vec<_>>()
    };
    let words = |line: &str, end: &str| line.split(' ').filter(|w| w.ends_with(end)).count();
    let without = Folders::of(Path::new(""), None);
    for n in [10, 60, 90, 120] {
        let line = |folders| {
            summed(
                secret_list_of(std::iter::empty(), &of(n), folders),
                &[6; 16],
            )
        };
        let (with, plain) = (line(&folders()), line(&without));
        assert!(sums::parse(&with).is_ok());
        let held = secret_list_of(std::iter::empty(), &of(n), &folders());
        let room = sums::MOST_SUMS - held.whole.len() - held.lines.len();
        let forms = held.forms.len().min(room);
        assert_eq!(words(&plain, ":form"), forms);
        assert_eq!(
            words(&with, ":form"),
            (forms + held.in_files.len()).min(room)
        );
        for word in plain.split(' ').skip(1) {
            assert!(with.split(' ').any(|w| w == word), "{n}: {word}");
        }
    }
}

/// The harm: each place that names the home is stars, for the home itself was held.
#[test]
fn the_home_alone_adds_no_form() {
    for value in [
        HOME,
        "/home/account/",
        "/home/account/tehas",
        "/srv/other",
        r"\/home\/account",
        r"\/home\/account\/",
    ] {
        assert_eq!(folders().forms_in_files(value), Vec::<String>::new());
    }
}
