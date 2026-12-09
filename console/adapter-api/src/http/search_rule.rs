// The search rule: which variables of a GraphQL text are search strings,
// and whether one asks a single repository's issues. The same file is
// console/adapter-api/src/http/search_rule.rs and
// console/github/src/corpus/search_rule.rs, each included by its crate's
// gate; a law of tehas-github holds the two to the same bytes, and
// tehas-app/tehas-factory#4526 makes them one.

/// The variables operation `text` passes as the `query` of a `search`
/// field: its search strings. None for a text the rule refuses: a
/// `search` whose `query` is anything but one variable, a search
/// variable with a default, a comment, text that does not close, or
/// outside a string a character that is neither printable ASCII nor
/// GraphQL's whitespace, such as a byte order mark, which GraphQL skips.
fn searched(text: &str) -> Option<Vec<String>> {
    #[derive(PartialEq)]
    enum T {
        Word(String),
        Var(String),
        Str,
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
                while !at(i, "\"\"\"") {
                    if i >= chars.len() {
                        return None;
                    }
                    i += if at(i, "\\\"\"\"") { 4 } else { 1 };
                }
                i += 3;
            } else {
                i += 1;
                loop {
                    match chars.get(i) {
                        None | Some('\n' | '\r') => return None,
                        Some('\\') => i += 2,
                        Some('"') => break,
                        Some(_) => i += 1,
                    }
                }
                i += 1;
            }
            tokens.push(T::Str);
            continue;
        }
        if c == '#' || !matches!(c, ' '..='~' | '\t' | '\n' | '\r') {
            return None;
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
        if !matches!(c, ' ' | '\t' | '\n' | '\r' | ',') {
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
        let mut given = Vec::new();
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
                given.push(tokens.get(at + 2));
            }
        }
        match given.as_slice() {
            [Some(T::Var(v))] if depth == 0 && !v.is_empty() => found.push(v.clone()),
            _ => return None,
        }
    }
    // A variable's definition is `$v:`, its type, then `=` for a default.
    for (n, t) in tokens.iter().enumerate() {
        let T::Var(v) = t else { continue };
        if !found.contains(v) || tokens.get(n + 1) != Some(&T::Mark(':')) {
            continue;
        }
        let after = tokens[n + 2..]
            .iter()
            .find(|t| !matches!(t, T::Word(_) | T::Mark('[' | ']' | '!')));
        if after == Some(&T::Mark('=')) {
            return None;
        }
    }
    Some(found)
}

/// The qualifiers a search string may hold beside its one `repo:`: none
/// of them scopes a search to a repository or an account.
const QUALIFIERS: [&str; 9] = [
    "is", "label", "sort", "closed", "created", "updated", "in", "state", "no",
];

/// Whether search string `q` asks the issues of `repo` alone. It splits
/// into terms at the spaces outside quotes. One term is `repo:` and
/// `repo`, in any case, spelt plain: a lowercase key, no `-` before it
/// and no quote. Every other term is a plain word that is no boolean, a
/// quoted phrase, or a qualifier of [`QUALIFIERS`], negated or not: a
/// dated one's value of date and range characters alone, any other's a
/// list split by commas of plain values (`[A-Za-z0-9_.-]`) or quoted
/// phrases. A quote opens only where a term, a qualifier's value or an
/// item of its list starts, and closes only where it ends. A backslash,
/// a control character, a character GitHub may read as a space or not at
/// all, and outside quotes a bracket, `+`, `%` or anything but printable
/// ASCII are refused.
fn one_repository(q: &str, repo: &str) -> bool {
    let chars: Vec<char> = q.chars().collect();
    let mut terms: Vec<String> = vec![String::new()];
    let mut quoted = false;
    for (i, &c) in chars.iter().enumerate() {
        let unseen = (c.is_whitespace() && c != ' ')
            || matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            );
        if c == '\\' || c.is_control() || unseen {
            return false;
        }
        let Some(term) = terms.last_mut() else {
            return false;
        };
        if c == '"' {
            let fits = if quoted {
                matches!(chars.get(i + 1), None | Some(' ' | ','))
            } else {
                term.is_empty()
                    || (term.ends_with(':') && term.matches(':').count() == 1)
                    || (term.ends_with(',') && term.contains(':'))
            };
            if !fits {
                return false;
            }
            quoted = !quoted;
        } else if !quoted {
            match c {
                ' ' => {
                    terms.push(String::new());
                    continue;
                }
                '(' | ')' | '+' | '%' => return false,
                '!'..='~' => {}
                _ => return false,
            }
        }
        term.push(c);
    }
    if quoted {
        return false;
    }
    let phrase = |s: &str| {
        s.len() >= 2 && s.starts_with('"') && s.matches('"').count() == 2 && s.ends_with('"')
    };
    let mut repos = 0;
    for term in terms.iter().filter(|t| !t.is_empty()) {
        if term.starts_with('"') {
            if !phrase(term) {
                return false;
            }
            continue;
        }
        let Some((key, value)) = term.split_once(':') else {
            if ["OR", "AND", "NOT"]
                .iter()
                .any(|w| term.eq_ignore_ascii_case(w))
            {
                return false;
            }
            continue;
        };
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
        if !QUALIFIERS.contains(&key) || value.is_empty() {
            return false;
        }
        if matches!(key, "closed" | "created" | "updated") {
            if !value.chars().all(|c| {
                c.is_ascii_digit()
                    || matches!(c, 'T' | 'Z' | ':' | '.' | '<' | '>' | '=' | '*' | '-')
            }) {
                return false;
            }
            continue;
        }
        let mut rest = value;
        loop {
            let item = if rest.starts_with('"') {
                let end = rest[1..].find('"').map_or(rest.len(), |k| k + 2);
                &rest[..end]
            } else {
                rest.split(',').next().unwrap_or("")
            };
            let fits = if item.starts_with('"') {
                phrase(item)
            } else {
                !item.is_empty()
                    && item
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            };
            if !fits {
                return false;
            }
            match rest[item.len()..].strip_prefix(',') {
                Some(next) => rest = next,
                None if rest.len() == item.len() => break,
                None => return false,
            }
        }
    }
    repos == 1
}
