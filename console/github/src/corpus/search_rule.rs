// The search rule: which variables of a GraphQL text are search strings,
// and whether one asks a single repository's issues. The same file is
// console/adapter-api/src/http/search_rule.rs and
// console/github/src/corpus/search_rule.rs, each included by its crate's
// gate; a law of tehas-github holds the two to the same bytes, and
// tehas-app/tehas-factory#4526 makes them one.

/// The variables operation `text` passes as the `query` of a `search`
/// field: its search strings. None for a text the rule refuses.
fn searched(text: &str) -> Option<Vec<String>> {
    #[derive(PartialEq)]
    enum T {
        Word(String),
        Var(String),
        Mark(char),
    }
    let chars: Vec<char> = text.chars().collect();
    let word = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
    let at = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(k, c)| chars.get(i + k) == Some(&c))
    };
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        if c == '"' {
            if at(i, "\"\"\"") {
                i += 3;
                while i < chars.len() && !at(i, "\"\"\"") {
                    i += if at(i, "\\\"\"\"") { 4 } else { 1 };
                }
                i += 3;
            } else {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    i += if chars[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            continue;
        }
        if word(&c) || c == '$' {
            let start = i + usize::from(c == '$');
            i = start;
            while chars.get(i).is_some_and(word) {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            tokens.push(if c == '$' { T::Var(w) } else { T::Word(w) });
            continue;
        }
        if !c.is_whitespace() && c != ',' {
            tokens.push(T::Mark(c));
        }
        i += 1;
    }
    let mut found = Vec::new();
    for (n, t) in tokens.iter().enumerate() {
        if *t != T::Word("search".into()) || tokens.get(n + 1) != Some(&T::Mark('(')) {
            continue;
        }
        let mut depth = 0;
        for (k, t) in tokens[n + 1..].iter().enumerate() {
            match t {
                T::Mark('(' | '[' | '{') => depth += 1,
                T::Mark(')' | ']' | '}') => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            let at = n + 1 + k;
            if depth == 1
                && *t == T::Word("query".into())
                && tokens.get(at + 1) == Some(&T::Mark(':'))
            {
                if let Some(T::Var(v)) = tokens.get(at + 2) {
                    found.push(v.clone());
                }
            }
        }
    }
    Some(found)
}

/// The qualifiers a search string may hold beside its one `repo:`: none
/// of them scopes a search to a repository or an account.
const QUALIFIERS: [&str; 9] = [
    "is", "label", "sort", "closed", "created", "updated", "in", "state", "no",
];

/// Whether search string `q` asks the issues of `repo` alone: one
/// `repo:` qualifier of it, in any case, spelt plain and not negated,
/// and beside it only the qualifiers of [`QUALIFIERS`], plain words and
/// quoted phrases, split by spaces. A backslash, a control character,
/// a quote that does not close, a boolean word, a bracket, `+`, `%` or
/// any character outside printable ASCII outside quotes is text the
/// gate does not read, and is refused with the rest.
fn one_repository(q: &str, repo: &str) -> bool {
    let mut terms: Vec<String> = vec![String::new()];
    let mut quoted = false;
    for c in q.chars() {
        if c == '\\' || c.is_control() {
            return false;
        }
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                terms.push(String::new());
                continue;
            }
            '(' | ')' | '+' | '%' if !quoted => return false,
            '!'..='~' => {}
            _ if !quoted => return false,
            _ => {}
        }
        if let Some(t) = terms.last_mut() {
            t.push(c);
        }
    }
    if quoted {
        return false;
    }
    let mut repos = 0;
    for term in terms.iter().filter(|t| !t.is_empty()) {
        // The colons outside quotes: the first ends the qualifier's name.
        let mut quoted = false;
        let colons: Vec<usize> = term
            .char_indices()
            .filter(|(_, c)| {
                quoted ^= *c == '"';
                *c == ':' && !quoted
            })
            .map(|(i, _)| i)
            .collect();
        let Some(&at) = colons.first() else {
            if ["OR", "AND", "NOT"]
                .iter()
                .any(|w| term.eq_ignore_ascii_case(w))
            {
                return false;
            }
            continue;
        };
        let (key, value) = (&term[..at], &term[at + 1..]);
        if key == "repo" {
            let plain = value.split('/').count() == 2
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
            if !plain || !value.eq_ignore_ascii_case(repo) {
                return false;
            }
            repos += 1;
            continue;
        }
        let key = key.strip_prefix('-').unwrap_or(key);
        let dated = matches!(key, "closed" | "created" | "updated");
        if !QUALIFIERS.contains(&key) || (colons.len() > 1 && !dated) {
            return false;
        }
    }
    repos == 1
}
