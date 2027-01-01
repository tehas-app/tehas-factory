use super::{reach, Reader, HELD_MOST, LEAST, MOST, PIECES, PIECE_MOST};
use crate::mask::{build, held_values, mask_by, secret_list, Values};

/// The values of `models` as the whole text masks hold them, and their reach.
fn held(models: &[&str]) -> (Values, usize) {
    let models: Vec<String> = models.iter().map(|m| m.to_string()).collect();
    let list = secret_list(std::iter::empty(), &models);
    let values = held_values(&list.whole, &list.forms, &build);
    let reach = reach(&list, &values);
    (values, reach)
}

fn read(
    values: &Values,
    reach: usize,
    least: usize,
    most: usize,
    text: impl AsRef<[u8]>,
) -> String {
    let reader = Reader {
        values,
        sums: None,
        reach,
        every_end: false,
        least,
        most,
    };
    let mut out = Vec::new();
    reader.read(&mut text.as_ref(), &mut out).unwrap();
    String::from_utf8(out).unwrap()
}

fn whole(values: &Values, text: &str) -> String {
    mask_by(values, None, text, false)
}

/// A small generator of the same numbers on every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const SPREAD: &str = "first line of one secret\nsecond line of it";
const THREE: &str = "x7Kp2mQ9w\nz4Lr8nT1v\nw3Jd5fH6u";
const ONE: &str = "a value on one line";

/// A text of `n` parts: lines, key blocks and their markers, tokens, and the
/// values of several lines whole, cut off, or each line apart.
fn text_of(numbers: &mut Numbers, n: usize) -> String {
    let token = format!("ghp_{}", "A1b2".repeat(9));
    let parts = [
        "12:00:00 agent the cycle reads a file\n".to_string(),
        "\n".to_string(),
        "a line with no end ".to_string(),
        format!("{SPREAD}\n"),
        SPREAD.to_string(),
        "first line of one secret\n".to_string(),
        "second line of it\n".to_string(),
        format!("{THREE} and on\n"),
        "x7Kp2mQ9w\nz4Lr8nT1v\n".to_string(),
        format!("{ONE}\n"),
        "-----BEGIN RSA PRIVATE KEY-----\n".to_string(),
        "MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n".to_string(),
        "-----END RSA PRIVATE KEY-----\n".to_string(),
        "-----END EC PRIVATE KEY----- then\n".to_string(),
        "-----BEGIN EC PRIVATE KEY-----***\n".to_string(),
        "-----END \n".to_string(),
        format!("push with {token} failed\n"),
        "GH_TOKEN=abc and 192.0.2.3\n".to_string(),
    ];
    (0..n)
        .map(|_| parts[numbers.below(parts.len())].as_str())
        .collect()
}

#[test]
fn a_text_read_in_pieces_is_masked_as_the_whole_text() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let mut differ = Vec::new();
    let mut texts = 0;
    PIECES.with(|n| n.set(0));
    for models in [&[SPREAD, THREE, ONE][..], &[ONE][..]] {
        let (values, reach) = held(models);
        assert!(reach < usize::MAX);
        for _ in 0..1500 {
            let n = 1 + numbers.below(200);
            let text = text_of(&mut numbers, n);
            let masked = whole(&values, &text);
            for least in [1, 7, 64] {
                texts += 1;
                let read = read(&values, reach, least, text.len() + 1, &text);
                if read != masked {
                    differ.push((text.clone(), least, read, masked.clone()));
                }
            }
        }
    }
    assert!(differ.is_empty(), "{:#?}", &differ[..differ.len().min(3)]);
    // The texts were cut, not read whole.
    let pieces = PIECES.with(std::cell::Cell::get);
    assert!(pieces > 2 * texts, "{pieces} pieces of {texts} texts");
}

#[test]
fn a_long_text_is_masked_in_pieces_of_a_bounded_length() {
    let (values, reach) = held(&[ONE]);
    let token = format!("ghp_{}", "A1b2".repeat(9));
    let lines = format!(
        "12:00:00 agent the cycle reads a file\npush with {token} failed\n{ONE}\n\
         -----BEGIN RSA PRIVATE KEY-----\nMIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n\
         -----END RSA PRIVATE KEY-----\n"
    );
    let times = (24 << 20) / lines.len();
    let text = lines.repeat(times);
    PIECE_MOST.with(|most| most.set(0));
    let read = read(&values, reach, LEAST, MOST, &text);
    let most = PIECE_MOST.with(std::cell::Cell::get);
    assert!(most <= MOST, "a piece of {most} bytes");
    let once = "12:00:00 agent the cycle reads a file\npush with ghp_*** failed\n***\n\
                -----BEGIN RSA PRIVATE KEY-----***\n";
    assert!(
        read == once.repeat(times),
        "the long text is masked otherwise"
    );
}

#[test]
fn past_the_most_a_key_block_hides_to_its_footer_and_the_rest_to_the_end() {
    let (values, reach) = held(&[SPREAD, ONE]);
    let body = "MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n".repeat(40);
    let token = format!("ghp_{}", "A1b2".repeat(9));
    let header = "-----BEGIN RSA PRIVATE KEY-----";
    // A footer of its own words: the text after it is masked as the whole
    // text masks it. Another footer first: the block runs to the end.
    for text in [
        format!("before\n{header}\n{body}-----END RSA PRIVATE KEY----- {token}\n{ONE}\nlast\n"),
        format!("before\n{header}\n{body}-----END RSA PRIVATE KEY-----"),
        format!("before\n{header}\n{body}-----END EC PRIVATE KEY-----\n{body}-----END RSA PRIVATE KEY-----\nafter\n"),
        format!("before\n{header}\n{body}"),
    ] {
        assert_eq!(read(&values, reach, 16, 256, &text), whole(&values, &text));
    }
    // A line longer than the most, or values open past it: the rest goes.
    let (one, none) = held(&[ONE]);
    let long = format!("before\n{}\n{token} after\n", "y".repeat(600));
    assert_eq!(read(&one, none, 16, 256, &long), "before\n***");
    let chain = format!("before\n{}\n{ONE}\n", SPREAD.repeat(160));
    assert_eq!(read(&values, reach, 16, 4096, &chain), "before\n***");
}

#[test]
fn less_than_twice_the_most_of_the_input_is_held_at_once() {
    // A line is cut off and a key block is kept, which long lines hold open
    // past the most: what is kept and one more line stay under the bound.
    // Invalid bytes after the footer are kept as they came, not as the
    // three bytes of a U+FFFD each, and a long line follows them.
    let (values, reach) = held(&[ONE]);
    let header = "-----BEGIN RSA PRIVATE KEY-----";
    let footer = "-----END RSA PRIVATE KEY-----";
    let (least, most) = (128, 256);
    let long = format!("{}\n", "B".repeat(most - 1));
    for lines in 0..3 {
        for invalid in [0, most - footer.len() - 1] {
            let body = "MIIBOgIBAAJBAKj34GkxFhD90vcNLYLInFEX6Ppy1tPf\n".repeat(lines);
            let mut text = format!("a\n{header}\n{body}{long}{long}{footer}").into_bytes();
            text.extend(std::iter::repeat_n(0xFF, invalid));
            text.extend(format!("\n{long}after\n").bytes());
            HELD_MOST.with(|held| held.set(0));
            let read = read(&values, reach, least, most, &text);
            let held = HELD_MOST.with(std::cell::Cell::get);
            assert!(held < 2 * most, "{held} bytes held");
            assert_eq!(read, whole(&values, &String::from_utf8_lossy(&text)));
        }
    }
}

#[test]
fn a_value_of_several_lines_is_read_far_enough_past_an_end() {
    // Values of one line hold no end; one of several lines holds them for
    // its length and what every pass may choose near the end of the text.
    assert_eq!(held(&[ONE]).1, 0);
    let (values, reach) = held(&[SPREAD, ONE]);
    let Values::Steps(steps) = &values else {
        panic!("the mask is not built");
    };
    let steps = steps.iter().filter(|step| !step.is_form()).count();
    let pass = SPREAD.len() * (SPREAD.len().div_ceil(3) + 1);
    assert_eq!(reach, 36 * SPREAD.len() + steps * pass);
    assert_eq!(held(&["two lines\nwith a * in"]).1, usize::MAX);
}

/// Line ends of a break, of a return and a break, and of a return alone, in
/// the text, and the first two in the values, and a reader that gives a few bytes at a time: a return may be the
/// last of what it gives.
#[test]
fn a_text_with_returns_read_in_pieces_is_masked_as_the_whole_text() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let returns = SPREAD.replace('\n', "\r\n");
    PIECES.with(|n| n.set(0));
    let mut texts = 0;
    let mut shown = 0;
    for models in [&[SPREAD, THREE, ONE][..], &[&returns, THREE]] {
        let (values, reach) = held(models);
        assert!(reach < usize::MAX);
        for round in 0..600 {
            let n = 1 + numbers.below(200);
            let mut text = String::new();
            for part in text_of(&mut numbers, n).split_inclusive('\n') {
                match part.strip_suffix('\n') {
                    Some(line) if round % 2 == 0 || numbers.below(2) == 0 => {
                        text.push_str(line);
                        let alone = round % 3 == 0 && numbers.below(4) == 0;
                        text.push_str(if alone { "\r" } else { "\r\n" });
                    }
                    _ => text.push_str(part),
                }
            }
            let masked = whole(&values, &text);
            let plain = masked.replace("\r\n", "\n").replace('\r', "\n");
            shown += usize::from(plain.contains(SPREAD));
            for least in [1, 7, 64] {
                texts += 1;
                let reader = Reader {
                    values: &values,
                    sums: None,
                    reach,
                    every_end: false,
                    least,
                    most: text.len() + 1,
                };
                let mut given = std::io::BufReader::with_capacity(least, text.as_bytes());
                let mut out = Vec::new();
                reader.read(&mut given, &mut out).unwrap();
                assert_eq!(String::from_utf8(out).unwrap(), masked, "{text:?}");
            }
        }
    }
    assert_eq!(shown, 0, "texts that show a value");
    let pieces = PIECES.with(std::cell::Cell::get);
    assert!(pieces > texts, "{pieces} pieces of {texts} texts");
}

/// How far the text goes on past a line end is counted without its returns: a
/// value is met whatever returns stand in it, so a text long by them alone is
/// not read far enough to be cut.
#[test]
fn returns_do_not_count_for_how_far_a_text_goes_on() {
    let (values, reach) = held(&["first-half-4417\nsecond-half-9026"]);
    let reader = Reader {
        values: &values,
        sums: None,
        reach,
        every_end: false,
        least: 1,
        most: usize::MAX,
    };
    let past = |more: &str| format!("a line\n{more}");
    assert_eq!(reader.cut(past(&"x".repeat(reach)).as_bytes()), Some(7));
    assert_eq!(reader.cut(past(&"x".repeat(reach - 1)).as_bytes()), None);
    let returns = format!("{}{}", "x".repeat(reach - 1), "\r".repeat(reach));
    assert_eq!(reader.cut(past(&returns).as_bytes()), None);
}
