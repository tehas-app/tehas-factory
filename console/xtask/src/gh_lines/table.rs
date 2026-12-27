//! The rows of api/forge/subset.toml as gh-lines holds a line to them: the
//! shape in a row's `line`, read by the rules the file's own head gives.

use serde::Deserialize;

use super::source::HOLE;

#[derive(Deserialize)]
struct File {
    line: Vec<Written>,
}

#[derive(Deserialize)]
struct Written {
    id: String,
    line: String,
    phase: u8,
}

/// A row of the table.
#[derive(Debug)]
pub struct Row {
    pub id: String,
    /// Whether tehas-forge serves it: phase 4 is refused until then.
    pub served: bool,
    /// The words it begins with; a word in capitals in a path is a value.
    lead: Vec<String>,
    /// Its value beside the flags, by the table's word for it.
    about: Option<String>,
    flags: Vec<Flag>,
    /// Of the flags of each, by their places in `flags`, one has to be there.
    must: Vec<Vec<usize>>,
}

#[derive(Debug)]
struct Flag {
    name: String,
    value: Option<String>,
}

/// How a row takes a line.
pub struct Fit {
    /// What the line has to get from a part that is not read: the fewer the
    /// better the row fits.
    loose: usize,
    /// The words that stand in the table as they are.
    exact: usize,
    /// Whether the line has flags, or none, that its place does not say.
    pub open: bool,
    /// The line with a value for each part that is filled in, or None where
    /// the value decides and the source does not say it at the place.
    pub words: Option<Vec<String>>,
}

impl Fit {
    /// Whether the row takes each word as it stands and asks for no other.
    pub fn tight(&self) -> bool {
        self.loose == 0
    }

    /// The best fit first.
    pub fn rank(&self) -> (usize, std::cmp::Reverse<usize>) {
        (self.loose, std::cmp::Reverse(self.exact))
    }
}

pub fn rows(text: &str) -> Result<Vec<Row>, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    file.line.iter().map(row).collect()
}

/// A word of the table that stands for a value: `N`, `O/R`, `FIELD=V`.
fn stands_for(word: &str) -> bool {
    word.contains(|c: char| c.is_ascii_uppercase()) && !word.starts_with(['-', '.'])
}

fn row(written: &Written) -> Result<Row, String> {
    let bad = |why: &str| format!("the row {}: {why}: {}", written.id, written.line);
    // What follows a `;` or a comma and a space is said to a reader.
    let shape = written.line.split(';').next().unwrap_or_default();
    let mut shape = shape.split(", ").next().unwrap_or_default().to_string();
    for mark in ["[", "]", "(", ")", "|"] {
        shape = shape.replace(mark, &format!(" {mark} "));
    }
    let shape = shape.replace("...", "");
    let mut row = Row {
        id: written.id.clone(),
        served: written.phase == 1,
        lead: Vec::new(),
        about: None,
        flags: Vec::new(),
        must: Vec::new(),
    };
    let mut words = shape.split_whitespace().peekable();
    let (mut inside, mut one_of) = ("", Vec::new());
    while let Some(word) = words.next() {
        match word {
            "[" | "(" if inside.is_empty() => inside = word,
            "]" | ")" if !inside.is_empty() => {
                if inside == "(" {
                    row.must.push(std::mem::take(&mut one_of));
                }
                inside = "";
            }
            "|" if !inside.is_empty() => {}
            "[" | "(" | "]" | ")" | "|" => return Err(bad("its brackets are not read")),
            flag if flag.starts_with('-') && !row.lead.is_empty() => {
                let value = words.next_if(|w| !w.starts_with('-') && !"[]()|".contains(w));
                match inside {
                    "" => row.must.push(vec![row.flags.len()]),
                    "(" => one_of.push(row.flags.len()),
                    _ => {}
                }
                row.flags.push(Flag {
                    name: flag.to_string(),
                    value: value.map(str::to_string),
                });
            }
            value if !value.contains('/') && stands_for(value) => {
                if row.about.replace(value.to_string()).is_some() {
                    return Err(bad("two values beside its flags"));
                }
            }
            word if row.about.is_none() && row.flags.is_empty() => row.lead.push(word.to_string()),
            _ => return Err(bad("a word that is not read")),
        }
    }
    match row.lead.is_empty() || !inside.is_empty() {
        true => Err(bad("its shape is not read")),
        false => Ok(row),
    }
}

/// `said` with each hole filled for the table's word `word`, or None where
/// what stands in the hole decides whether the line is taken.
fn filled(word: &str, said: &str) -> Option<String> {
    if !said.contains(HOLE) {
        return Some(said.to_string());
    }
    let value = match word {
        "N" => "5",
        "OID" => "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "O/R" => "acme/widget",
        "F" => "/dev/null",
        "S" => "open",
        "C" => "FFAA00",
        "FIELDS" => return None,
        word if word.contains('=') => return None,
        word if !stands_for(word) => word,
        _ => "x",
    };
    Some(match said.chars().all(|c| c == HOLE) {
        true => value.to_string(),
        false => said.replace(HOLE, value),
    })
}

/// The value `said` without the holes behind it, `number{}`, and whether it has
/// any: they are flags, but where the value goes on in them, `title,{}`.
fn before_more(said: &str) -> (&str, bool) {
    let bare = said.trim_end_matches(HOLE);
    let goes_on = bare.is_empty() || bare.ends_with([',', '=', '/', ':', '-']);
    match goes_on {
        true => (said, false),
        false => (bare, bare != said),
    }
}

/// Whether the line's word `said` is the row's `word`, and what it is then.
fn lead(word: &str, said: &str, first: bool) -> Option<String> {
    if word == said || (first && said.chars().all(|c| c == HOLE)) {
        return Some(word.to_string());
    }
    let (words, parts) = (word.split('/'), said.split('/'));
    if !word.contains('/') || words.clone().count() != parts.clone().count() {
        return None;
    }
    let one = |(word, part): (&str, &str)| match stands_for(word) {
        true if part.is_empty() => None,
        true => filled(word, part),
        false => (word == part).then(|| part.to_string()),
    };
    let parts: Option<Vec<String>> = words.zip(parts).map(one).collect();
    Some(parts?.join("/"))
}

impl Row {
    /// Whether the row begins with the words `here` and has more of them, and
    /// has every flag that stands in `all`.
    pub fn begins(&self, here: &[String], all: &[String]) -> bool {
        let name = |word: &str| word.split('=').next().unwrap_or_default().to_string();
        let mut flags = all.iter().filter(|w| w.starts_with('-')).map(|w| name(w));
        self.lead.len() > here.len()
            && self.lead.starts_with(here)
            && flags.all(|flag| self.flags.iter().any(|f| f.name == flag))
    }

    /// How the row takes the line of these words, if it does. A hole where no
    /// value has its place can be any flags, or none.
    pub fn fit(&self, words: &[String]) -> Option<Fit> {
        let (mut line, mut exact, mut loose, mut open) = (Vec::new(), 0, 0, false);
        let mut whole = true;
        let mut fill = |line: &mut Vec<String>, value: Option<String>| match value {
            Some(value) => line.push(value),
            None => whole = false,
        };
        let mut rest = words.iter();
        for (n, word) in self.lead.iter().enumerate() {
            let said = rest.next()?;
            let first = n == 0 && self.lead.len() > 1;
            let whole = lead(word, said, first).or_else(|| {
                open = true;
                lead(word, said.trim_end_matches(HOLE), first)
            });
            line.push(whole?);
        }
        let mut about = self.about.as_deref();
        let mut there = vec![false; self.flags.len()];
        while let Some(said) = rest.next() {
            let holes = said.chars().take_while(|c| *c == HOLE).count();
            if !said.starts_with('-') {
                match about.take() {
                    Some(word) => {
                        open |= holes > 1;
                        fill(&mut line, filled(word, said));
                    }
                    None if holes == said.len() => {
                        open = true;
                        loose += 1;
                    }
                    None => return None,
                }
                continue;
            }
            let (name, joined) = match said.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (said.trim_end_matches(HOLE), None),
            };
            open |= joined.is_none() && name != said;
            if name.trim_start_matches('-').is_empty() {
                continue;
            }
            // A flag may stand twice in the table, once for each value.
            let mut taken = None;
            for (n, flag) in self.flags.iter().enumerate() {
                let Some(word) = flag.value.as_ref().filter(|_| flag.name == name) else {
                    if flag.name == name {
                        taken = Some((n, None));
                    }
                    continue;
                };
                let said = joined.as_ref().or(rest.as_slice().first())?;
                let (said, more) = before_more(said);
                let own = word == said
                    || word.split_once('=').is_some_and(|(key, _)| {
                        said.split_once('=').is_some_and(|(k, _)| k == key)
                    });
                if own || (taken.is_none() && (stands_for(word) || said.contains(HOLE))) {
                    exact += usize::from(own);
                    taken = Some((n, Some(filled(word, said))));
                    open |= more;
                }
            }
            let (n, value) = taken?;
            if value.is_some() && joined.is_none() {
                rest.next();
            }
            there[n] = true;
            line.push(name.to_string());
            if let Some(value) = value {
                fill(&mut line, value);
            }
        }
        if let Some(word) = about {
            loose += 1;
            fill(&mut line, filled(word, &HOLE.to_string()));
        }
        for one_of in &self.must {
            if one_of.iter().any(|n| there[*n]) {
                continue;
            }
            loose += 1;
            let flag = &self.flags[*one_of.first()?];
            line.push(flag.name.clone());
            if let Some(word) = &flag.value {
                fill(&mut line, filled(word, &HOLE.to_string()));
            }
            if !open {
                return None;
            }
        }
        if about.is_some() && !open {
            return None;
        }
        Some(Fit {
            loose,
            exact,
            open,
            words: whole.then_some(line),
        })
    }
}
