//! One reading of a `KEY=value` file: what `tehas disk` and `tehas setup`
//! take of `instance.env` and of `~/.config/tehas/env`, where `lib/config.sh`
//! sources them as shell.
//!
//! Two readers of one file must agree, or the same setting answers one command
//! and not the other. The file is the operator's and a program has no business
//! executing it, so it is read and not sourced: a comment, a blank line or a
//! line with no `=` is skipped rather than ending the file, `export ` is taken
//! off the front, and the last assignment of a key wins, because that is the
//! value a shell that sourced the file leaves in the environment. Where the
//! shell would expand a value, [`literal`] refuses it, so the two never part
//! in silence.
//!
//! [`entries`] reads a whole file strictly, for a check of a host env file
//! that is not this machine's: there a line that is no assignment is refused,
//! and a value of exactly [`REDACTED`], unquoted, stands for one that is set
//! and not shown. No working file holds that line: a shell that sources it
//! stops at the `<`. Quoted, `'<redacted>'` is an ordinary value.

use std::collections::BTreeMap;

/// The value that stands for a set value not shown, written unquoted.
pub const REDACTED: &str = "<redacted>";

/// What a file gives a name: a value, quotes taken off, or [`REDACTED`].
#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Value(String),
    Redacted,
}

/// The value `text` of a `KEY=value` file has for `name`, quotes taken off, or
/// nothing when the text holds no assignment of it. An empty value counts as
/// nothing: a key set to nothing is a key the file did not name.
pub fn value(text: &str, name: &str) -> Option<String> {
    last(text, name).and_then(|(value, _)| (!value.is_empty()).then_some(value))
}

/// As [`value`], but a value a shell would expand is refused rather than
/// taken as written: a `$` or a backtick outside single quotes. The shell
/// that sources the file and this reader would part on it. The refusal names
/// the key and not the value, which may be a token.
pub fn literal(text: &str, name: &str) -> Result<Option<String>, String> {
    match last(text, name) {
        Some((value, false)) if value.contains(['$', '`']) => Err(format!(
            "{name} holds a $ or a backtick: the file is read, not run as shell, so write the value itself"
        )),
        Some((value, _)) => Ok((!value.is_empty()).then_some(value)),
        None => Ok(None),
    }
}

/// Every name `text` assigns, each with the number of its last assignment's
/// line and what that gives, for a file that must hold nothing else. Err names
/// the first line that is not `NAME=value`, by its number, or the setting whose
/// value a shell would expand, by its line's number when the name does not start
/// as a setting's does; never a value.
pub fn entries(text: &str) -> Result<BTreeMap<String, (usize, Entry)>, String> {
    let mut found = BTreeMap::new();
    for (at, line) in text.lines().enumerate() {
        let Some(line) = statement(line) else {
            continue;
        };
        let Some((name, rest)) = line
            .split_once('=')
            .filter(|(name, _)| crate::settings::load::is_name(name.as_bytes()))
        else {
            return Err(format!("line {} is not NAME=value", at + 1));
        };
        let rest = rest.trim();
        let entry = if rest == REDACTED {
            Entry::Redacted
        } else {
            let (value, single) = parse(rest);
            if !single && value.contains(['$', '`']) {
                let name = if crate::settings::rules::ours(name) {
                    name.to_string()
                } else {
                    format!("line {}", at + 1)
                };
                return Err(format!(
                    "{name} holds a $ or a backtick: the file is read, not run as shell, so write the value itself"
                ));
            }
            Entry::Value(value)
        };
        found.insert(name.to_string(), (at + 1, entry));
    }
    Ok(found)
}

/// Every assignment of `text` with the value a shell that sources it gives
/// the name: quotes and backslashes read as the shell reads them, a comment
/// skipped, a later assignment of a name listed beside an earlier one. A
/// value the shell would expand is left out, since what it becomes is not in
/// the file. A quote that is never closed ends with its line, so the lines
/// after it are still read. For the mask, which wants each value a file
/// holds and not the one that wins.
pub fn assigned(text: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c == '#' {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
        } else if ends_word(c) {
            rest = &rest[c.len_utf8()..];
        } else {
            let (word, after) = word(rest);
            let pair = word.as_deref().and_then(|w| w.split_once('='));
            if let Some((name, value)) = pair {
                if crate::settings::load::is_name(name.as_bytes()) {
                    found.push((name.to_string(), value.to_string()));
                }
            }
            rest = after;
        }
    }
    found
}

fn ends_word(c: char) -> bool {
    c.is_ascii_whitespace() || ";&|()<>".contains(c)
}

/// The first word of `text` as a shell reads it, None where the shell would
/// expand a part of it or a quote is not closed, and the text after it.
fn word(text: &str) -> (Option<String>, &str) {
    let mut out = String::new();
    let mut expands = false;
    let mut quote = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|(_, n)| *n);
        match (quote, c) {
            (None, c) if ends_word(c) => return ((!expands).then_some(out), &text[at..]),
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if q == c => quote = None,
            (Some('\''), c) => out.push(c),
            (_, '\\') => match next {
                Some('\n') => drop(chars.next()),
                Some(n) if quote.is_none() || "$`\"\\".contains(n) => {
                    out.push(n);
                    chars.next();
                }
                _ => out.push(c),
            },
            (_, '`') => expands = true,
            (_, '$') => {
                let starts = |n: char| {
                    n.is_ascii_alphanumeric()
                        || "_{(*@#?$!-".contains(n)
                        || quote.is_none() && "'\"".contains(n)
                };
                expands |= next.is_some_and(starts);
                out.push(c);
            }
            (_, c) => out.push(c),
        }
    }
    if quote.is_some() {
        return (None, text.find('\n').map_or("", |end| &text[end..]));
    }
    ((!expands).then_some(out), "")
}

/// `text` with `line` in place of the first assignment of `name`, and every
/// later one taken out; at the end when the text has none. Every other line
/// keeps its bytes, its line end included. The one rewrite of a line of
/// `instance.env`, for `tehas setup`, `tehas config set` and the verbs of
/// `tehas plugin` that write.
///
/// A line is taken for `name` as [`assignments`] counts it, each line alone.
/// It does not keep what the file means when a counted line is part of a
/// larger shell construct: inside an `if`, a quote, a here-doc or a line
/// that runs on. `tehas config set` checks for that before it writes: a
/// name assigned on exactly one [`plain`] line or none, no here-doc and no
/// line outside a comment that ends in a backslash ([`runs_on`]), the lines
/// [`before`] each counted line asked of bash whether they form complete
/// commands, and a source of the new text, run once in its own environment,
/// that gives the values asked for and every other exported name the value
/// the old file gave it. Those checks guard an ordinary file against a
/// mistake; they do not prove the meaning of a crafted one kept.
pub fn with_line(text: &str, name: &str, line: &str) -> String {
    let prefix = format!("{name}=");
    let mut out = String::with_capacity(text.len() + line.len() + 1);
    let mut done = false;
    for l in text.split_inclusive('\n') {
        if !assigns(l, &prefix) {
            out.push_str(l);
        } else if !done {
            out.push_str(line);
            out.push('\n');
            done = true;
        }
    }
    if !done {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// `text` with no line that [`with_line`] takes for `name`, every other line
/// as it was, under the checks named there.
pub fn without(text: &str, name: &str) -> String {
    let prefix = format!("{name}=");
    let lines = text.split_inclusive('\n');
    lines.filter(|l| !assigns(l, &prefix)).collect()
}

/// How many lines of `text` [`with_line`] takes for `name`: each that, read
/// alone, blanks and `export ` taken off, starts `NAME=`.
pub fn assignments(text: &str, name: &str) -> usize {
    let prefix = format!("{name}=");
    text.split_inclusive('\n')
        .filter(|l| assigns(l, &prefix))
        .count()
}

fn assigns(line: &str, prefix: &str) -> bool {
    statement(line).is_some_and(|s| s.starts_with(prefix))
}

/// Whether every line of `text` that [`with_line`] takes for `name` is a
/// plain top-level `NAME=value`: from the line's first byte, no `export `, and
/// a value that is a word of letters, digits and `_ . , : / @ % + = -` alone,
/// or such a word in one pair of single or double quotes, blanks allowed
/// inside. Anything else is refused rather than read as shell: a redirection,
/// a here-doc, a trailing backslash, an open quote, a `;` or a `$`. It reads
/// each line alone: a block around the line, or a line before it that runs on
/// into it, is not seen.
pub fn plain(text: &str, name: &str) -> bool {
    let prefix = format!("{name}=");
    text.lines()
        .filter(|l| assigns(l, &prefix))
        .all(|l| l.strip_prefix(&prefix).is_some_and(plain_value))
}

/// The text of the lines before the first line [`with_line`] takes for
/// `name`, line ends kept, or None when no line is taken. A counted line
/// stands alone only when this text is complete shell, which bash is asked.
pub fn before<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("{name}=");
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        if assigns(l, &prefix) {
            return Some(&text[..at]);
        }
        at += l.len();
    }
    None
}

/// Whether `text` holds a here-doc, a `<<` that is not `<<<` on any line
/// that is not a comment, or a line that is not a comment and ends in a
/// backslash. Each can make a line [`with_line`] rewrites part of a larger
/// construct that `bash -n` on the lines before it does not refuse: the body
/// or the end of a here-doc, or the tail of the line before. Read as bytes,
/// not as shell: a `<<` in a quote counts too.
pub fn runs_on(text: &str) -> bool {
    text.lines().any(|l| {
        !l.trim_start().starts_with('#')
            && (l.ends_with('\\')
                || l.match_indices("<<")
                    .any(|(i, _)| !l[i + 2..].starts_with('<') && !l[..i].ends_with('<')))
    })
}

fn plain_value(value: &str) -> bool {
    let word = |w: &str, blanks: bool| {
        w.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || "_.,:/@%+=-".contains(c)
                || (blanks && (c == ' ' || c == '\t'))
        })
    };
    for q in ['\'', '"'] {
        if let Some(inner) = value.strip_prefix(q) {
            return inner.strip_suffix(q).is_some_and(|w| word(w, true));
        }
    }
    word(value, false)
}

/// A line without its blanks and its `export `, or None for a blank line or
/// a comment.
fn statement(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    Some(line.strip_prefix("export ").unwrap_or(line).trim())
}

/// A value as written, quotes taken off, and whether it was in single quotes.
fn parse(rest: &str) -> (String, bool) {
    let single = unquote(rest, '\'') != rest;
    let value = unquote(unquote(rest, '"'), '\'');
    (value.to_string(), single)
}

/// The last assignment of `name`, quotes taken off, and whether it was in
/// single quotes.
fn last(text: &str, name: &str) -> Option<(String, bool)> {
    let prefix = format!("{name}=");
    text.lines()
        .filter_map(statement)
        .filter_map(|line| line.strip_prefix(&prefix))
        .map(|rest| parse(rest.trim()))
        .next_back()
}

// One layer of matching quotes; an unmatched one is part of the value.
fn unquote(v: &str, q: char) -> &str {
    match v.strip_prefix(q).and_then(|v| v.strip_suffix(q)) {
        Some(inner) if v.len() >= 2 => inner,
        _ => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigned_reads_each_value_as_the_shell_gives_it() {
        let text = concat!(
            "# A_KEY=in-a-comment\n",
            "PLAIN=one # a note\n",
            "export TWO='a b' THREE=\"c \\\"d\\\" $\"\r\n",
            "PLAIN=again; NEXT=x\\ y\n",
            "LINES='first\nsecond'\n",
            "if [ -r \"$HOME/f\" ]; then IN=side; fi\n",
            "HOLDS=$OTHER RUNS=`date` SINGLE='$OTHER'\n",
            "9BAD=x EMPTY= EQ=a=b\n",
        );
        let got = assigned(text);
        let got: Vec<(&str, &str)> = got.iter().map(|(n, v)| (&n[..], &v[..])).collect();
        assert_eq!(
            got,
            [
                ("PLAIN", "one"),
                ("TWO", "a b"),
                ("THREE", "c \"d\" $"),
                ("PLAIN", "again"),
                ("NEXT", "x y"),
                ("LINES", "first\nsecond"),
                ("IN", "side"),
                ("SINGLE", "$OTHER"),
                ("EMPTY", ""),
                ("EQ", "a=b"),
            ]
        );
    }

    #[test]
    fn assigned_reads_on_after_a_quote_that_is_never_closed() {
        let got = assigned("BAD='open\nGOOD=yes");
        assert_eq!(got, [("GOOD".to_string(), "yes".to_string())]);
        assert!(assigned("").is_empty() && assigned("A").is_empty());
    }

    #[test]
    fn with_line_replaces_the_first_drops_the_rest_and_keeps_every_other_byte() {
        let text = "# keep me\r\nGH_TOKEN='s3cr3t'\nA=1\n  export A=2\nAB=3\n\nA_B=4\nlast";
        assert_eq!(
            with_line(text, "A", "A=9"),
            "# keep me\r\nGH_TOKEN='s3cr3t'\nA=9\nAB=3\n\nA_B=4\nlast"
        );
    }

    #[test]
    fn plain_takes_only_whole_top_level_assignments() {
        assert!(plain("", "A"));
        assert!(plain(
            "# A=0\nB=2 ; A=3\nA=1\nA='x y'\nA=\"x y\"\nAB=1;2\n",
            "A"
        ));
        for bad in [
            "if true; then\n  A=3\nfi\n",
            "export A=1\n",
            "A=1; B=2\n",
            "A=1 && B=2\n",
            "A=1 || B=2\n",
            "A=1 | cat\n",
            "A=$(nproc)\n",
            "A=`nproc`\n",
            "A=1 B=2\n",
            "A=1\tB=2\n",
            "A='x' y\n",
            "A=2<<true\nB=evil\ntrue\n",
            "A=2>/p\n",
            "A=2</p\n",
            "A=1\\\n0\n",
            "A=(1)\n",
            "A={1}\n",
            "A='1\n",
            "A=x'y'\n",
            "A='x'y\n",
            "A=\"$X\"\n",
            "A=~/x\n",
            "A=1#x\n",
        ] {
            assert!(!plain(bad, "A"), "{bad:?}");
        }
    }

    #[test]
    fn runs_on_finds_a_here_doc_or_a_trailing_backslash_outside_a_comment() {
        for bad in [
            "cat <<EOF\nA=1\nEOF\n",
            "A=1\n: <<-'X'\nX\n",
            "B=x<<y\n",
            "B=1 \\\nA=2\n",
            "B=1\\",
        ] {
            assert!(runs_on(bad), "{bad:?}");
        }
        for good in [
            "",
            "A=1\n# cat <<EOF\n  # <<x\n",
            "read -r B <<< \"x\"\nA=1\n",
            "B='a \\ b'\n",
            "# a comment ends \\\nA=1\n",
            "# a || b &&\n  # x |\nA=1\n",
            "B='a | b'\n",
            "[[ -e / ]] &&\nA=2\n",
            "if [ -r \"$HOME/p.env\" ]; then\n  . \"$HOME/p.env\"\nfi\nA=1\n",
        ] {
            assert!(!runs_on(good), "{good:?}");
        }
    }

    #[test]
    fn before_is_the_text_above_the_first_counted_line() {
        assert_eq!(before("", "A"), None);
        assert_eq!(before("B=1\n# A=0\n", "A"), None);
        assert_eq!(before("A=1\nB=2\n", "A"), Some(""));
        assert_eq!(
            before("# x\r\nif y; then\n  export A=1\nfi\nA=2\n", "A"),
            Some("# x\r\nif y; then\n")
        );
    }

    #[test]
    fn assignments_counts_the_lines_with_line_takes() {
        assert_eq!(assignments("", "A"), 0);
        assert_eq!(assignments("# A=0\nAB=1\nB=2 ; A=3\n", "A"), 0);
        assert_eq!(assignments("A=1\n", "A"), 1);
        assert_eq!(
            assignments("if x; then\nA=1\nfi\n  export A=2\nN='a\nA=3\nb'\n", "A"),
            3
        );
    }

    #[test]
    fn with_line_adds_a_new_name_at_the_end() {
        assert_eq!(with_line("", "A", "A=1"), "A=1\n");
        assert_eq!(with_line("B=2\n", "A", "A=1"), "B=2\nA=1\n");
        assert_eq!(with_line("B=2", "A", "A=1"), "B=2\nA=1\n");
        assert_eq!(with_line("# A=0\n", "A", "A=1"), "# A=0\nA=1\n");
    }

    #[test]
    fn a_comment_or_blank_line_does_not_end_the_file() {
        let text = "# the settings of this instance\n\nTEHAS_SCRATCH_DIR=/var/tmp/tehas\n\
                    # a comment that is not an assignment\nTEHAS_DISK_WAIT=20\nno equals here\n";
        assert_eq!(
            value(text, "TEHAS_SCRATCH_DIR").as_deref(),
            Some("/var/tmp/tehas")
        );
        assert_eq!(value(text, "TEHAS_DISK_WAIT").as_deref(), Some("20"));
        assert_eq!(value(text, "TEHAS_REPO"), None);
    }

    #[test]
    fn the_last_assignment_wins() {
        let text = "TEHAS_REPO=a/b\nexport TEHAS_REPO=\"c/d\"\nOTHER_TEHAS_REPO=e/f\n";
        assert_eq!(value(text, "TEHAS_REPO").as_deref(), Some("c/d"));
        assert_eq!(value(text, "OTHER_TEHAS_REPO").as_deref(), Some("e/f"));
    }

    #[test]
    fn quotes_come_off_and_a_stray_one_stays() {
        let text = "X='y'\nZ=\"\nQ=\"a'b\"\n";
        assert_eq!(value(text, "X").as_deref(), Some("y"));
        assert_eq!(value(text, "Z").as_deref(), Some("\""));
        assert_eq!(value(text, "Q").as_deref(), Some("a'b"));
    }

    #[test]
    fn an_empty_assignment_is_no_value() {
        let text = "A=\nB=\"\"\nC=\n";
        assert_eq!(value(text, "A"), None);
        assert_eq!(value(text, "B"), None);
        assert_eq!(value(text, "C"), None);
    }

    #[test]
    fn a_later_empty_assignment_takes_the_key_away() {
        // What a shell leaves after `K=v; K=`: the key is set to nothing, so
        // the file names no value for it.
        let text = "A=one\nA=\n";
        assert_eq!(value(text, "A"), None);
    }

    #[test]
    fn a_value_a_shell_would_expand_is_refused_and_not_shown() {
        for text in [
            "GH_TOKEN=$(cat /secret/token)\n",
            "GH_TOKEN=\"$HOME/x\"\n",
            "GH_TOKEN=`cat t`\n",
            "GH_TOKEN=${X}\n",
        ] {
            let why = literal(text, "GH_TOKEN").unwrap_err();
            assert!(why.starts_with("GH_TOKEN holds a $ or a backtick"), "{why}");
            assert!(!why.contains("secret") && !why.contains("HOME"), "{why}");
        }
        // Single quotes keep a `$` as the shell keeps it.
        assert_eq!(literal("X='a$b'\n", "X"), Ok(Some("a$b".into())));
        assert_eq!(literal("X=/srv/x\n", "X"), Ok(Some("/srv/x".into())));
        assert_eq!(literal("X=\n", "X"), Ok(None));
        assert_eq!(literal("", "X"), Ok(None));
        // The last assignment decides, as in a shell.
        assert_eq!(literal("X=$Y\nX=/z\n", "X"), Ok(Some("/z".into())));
    }

    #[test]
    fn entries_read_every_assignment_and_the_unquoted_marker() {
        let text =
            "# host\n\nexport TEHAS_MODEL_KEY_A=<redacted>\nTEHAS_MODEL_KEY_B='<redacted>'\n\
                    TEHAS_MCP=on\nTEHAS_MCP=off\nTEHAS_MODEL_KEY_C=\"<redacted>\"\n";
        let got = entries(text).unwrap();
        assert_eq!(got["TEHAS_MODEL_KEY_A"], (3, Entry::Redacted));
        // Quoted, it is a value a shell would set, so it is checked as one.
        assert_eq!(got["TEHAS_MODEL_KEY_B"].1, Entry::Value(REDACTED.into()));
        assert_eq!(got["TEHAS_MODEL_KEY_C"].1, Entry::Value(REDACTED.into()));
        assert_eq!(got["TEHAS_MCP"], (6, Entry::Value("off".into())));
        assert_eq!(got.len(), 4);
    }

    #[test]
    fn entries_refuse_a_line_that_is_no_assignment_by_its_number() {
        for (text, why) in [
            ("A=1\nno equals here\n", "line 2 is not NAME=value"),
            ("1A=x\n", "line 1 is not NAME=value"),
            ("=secret\n", "line 1 is not NAME=value"),
            ("A B=secret\n", "line 1 is not NAME=value"),
            (
                "TEHAS_K=$(cat secret)\n",
                "TEHAS_K holds a $ or a backtick: the file is read, not run as shell, so write the value itself",
            ),
            (
                "A=1\nK=$(cat secret)\n",
                "line 2 holds a $ or a backtick: the file is read, not run as shell, so write the value itself",
            ),
        ] {
            assert_eq!(entries(text).unwrap_err(), why, "{text:?}");
        }
        assert_eq!(
            entries("K='a$b'\n").unwrap()["K"].1,
            Entry::Value("a$b".into())
        );
    }

    #[test]
    fn a_key_needs_the_whole_name_before_the_equals() {
        let text = "TEHAS_HOME_X=/x\n";
        assert_eq!(value(text, "TEHAS_HOME"), None);
    }
}
