//! Generated interleavings of whole keys over one to four entries and two
//! speakers: the file holds no body line, the seed of the file holds open
//! every key the writer holds open, and a reader that steps the raw lines
//! mutes every body line.

use super::*;

// What one line of an interleaving is: a header, a run of body lines, a
// footer at its line's start, the two of them on one line over shared
// dashes, or another speaker's plain line. The index names the key's place
// in the picked keys.
enum Move {
    Header(usize),
    Body(usize),
    Footer(usize),
    Junction(usize, usize),
    Plain,
}

// The keys the model holds open: the place in the picked keys of each
// standing key, the last opened last. A header pushes, a footer at its
// line's start closes the last open key of its words, and the junction
// closes one and opens the next. A key stays open at most 2048 lines after
// the latest header.
struct Model {
    open: Vec<usize>,
    seen: usize,
}

impl Model {
    fn line(&mut self, m: &Move, words: &[&str]) {
        if !self.open.is_empty() {
            self.seen += 1;
            if self.seen >= 2048 {
                self.open.clear();
            }
        }
        match m {
            Move::Header(k) => {
                self.open.push(*k);
                self.seen = 0;
            }
            Move::Footer(k) => {
                if let Some(at) = self.open.iter().rposition(|w| words[*w] == words[*k]) {
                    self.open.remove(at);
                }
            }
            Move::Junction(a, b) => {
                if let Some(at) = self.open.iter().rposition(|w| words[*w] == words[*a]) {
                    self.open.remove(at);
                }
                self.open.push(*b);
                self.seen = 0;
            }
            Move::Body(..) | Move::Plain => {}
        }
    }
}

fn one_interleaving(all: &[Made], draw: &mut Draw, stray: bool) {
    let pool = [6usize, 8, 0];
    let picked: Vec<usize> = match 2 + draw.below(2) {
        2 => vec![pool[draw.below(3)], pool[draw.below(3)]],
        _ => vec![
            pool[draw.below(3)],
            pool[draw.below(3)],
            pool[draw.below(3)],
        ],
    };
    let words: Vec<&str> = picked.iter().map(|k| all[*k].words).collect();
    let bodies: Vec<&[String]> = picked.iter().map(|k| all[*k].body.as_slice()).collect();
    let mut moves: Vec<Move> = Vec::new();
    if stray {
        // A stray header and enough plain lines before the real key that its
        // body straddles the 2048th line after the latest header.
        moves.push(Move::Header(0));
        moves.extend((0..2040).map(|_| Move::Plain));
    }
    for k in 0..picked.len() {
        moves.push(Move::Header(k));
        let runs = 1 + draw.below(3);
        for r in 0..runs {
            moves.push(Move::Body(k));
            let _ = r;
        }
        if draw.below(3) == 0 && picked.len() > 1 {
            let other = (k + 1) % picked.len();
            moves.push(Move::Junction(k, other));
            moves.push(Move::Body(other));
            moves.push(Move::Footer(other));
        }
        if draw.below(4) > 0 {
            moves.push(Move::Footer(k));
        }
        if draw.below(2) == 0 {
            moves.push(Move::Plain);
        }
    }
    let lines: Vec<String> = moves
        .iter()
        .map(|m| match m {
            Move::Header(k) => format!("-----BEGIN {}-----", words[*k]),
            Move::Body(k) => bodies[*k][1].clone(),
            Move::Footer(k) => format!("-----END {}-----", words[*k]),
            Move::Junction(a, b) => format!("-----END {}-----BEGIN {}-----", words[*a], words[*b]),
            Move::Plain => "agent b: build ok".to_string(),
        })
        .collect();
    let n_entries = 1 + draw.below(4);
    let mut bounds: Vec<usize> = if lines.len() > 1 {
        (1..n_entries)
            .map(|_| 1 + draw.below(lines.len() - 1))
            .collect()
    } else {
        Vec::new()
    };
    bounds.sort_unstable();
    bounds.dedup();
    let mut starts = vec![0];
    starts.extend(bounds.iter().copied());
    starts.push(lines.len());
    let entries: Vec<String> = starts
        .windows(2)
        .map(|w| {
            let chunk = lines[w[0]..w[1]].join("\n");
            match draw.below(3) {
                1 => kind(1, &chunk),
                2 => kind(2, &chunk),
                _ => kind(0, &chunk),
            }
        })
        .collect();
    let all_body: Vec<String> = bodies.iter().flat_map(|b| b.iter().cloned()).collect();
    for sums in [false, true] {
        for restart in [false, true] {
            let bare = setup(&[], &[]);
            let file = written(&bare, sums, &entries, restart);
            assert!(
                shown_body(&file, &all_body).is_none(),
                "picked {picked:?} {sums} {restart}: {file:?}"
            );
            // (ii) the seed of the file so far holds open every key the
            // writer holds open: a body line of a standing key reads as one.
            if !restart && !stray {
                let mut model = Model {
                    open: Vec::new(),
                    seen: 0,
                };
                let mut next = 0;
                for e in 1..entries.len() {
                    while next < starts[e] {
                        model.line(&moves[next], &words);
                        next += 1;
                    }
                    let so_far = written(&bare, sums, &entries[..e], false);
                    let text = format!("{}\n", so_far.join("\n"));
                    for k in &model.open {
                        let mut seed = KeyState::seeded(&text);
                        assert!(
                            seed.step(&bodies[*k][1]),
                            "the seed lost a standing key {picked:?} {sums}: {text:?}"
                        );
                    }
                }
            }
            // (iii) a reader that steps the raw lines mutes every body line
            // while a key stands open.
            let mut state = KeyState::new();
            let mut model = Model {
                open: Vec::new(),
                seen: 0,
            };
            for (i, m) in moves.iter().enumerate() {
                model.line(m, &words);
                let muted = state.step(&lines[i]);
                if matches!(m, Move::Body(..)) && !model.open.is_empty() {
                    assert!(
                        muted,
                        "a body line printed while a key stood open {picked:?} {sums}: {lines:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_generated_interleaving_of_keys_hides_its_bodies_in_the_file_and_to_the_seed() {
    let all = keys(Last::One);
    let mut draw = Draw::new(0x25ad_5eed);
    for _ in 0..220 {
        one_interleaving(&all, &mut draw, false);
    }
    for _ in 0..10 {
        one_interleaving(&all, &mut draw, true);
    }
}
