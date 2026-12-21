use super::{reach, Reader, HELD_MOST, LEAST, MOST, PIECES, PIECE_MOST};
use crate::mask::{build, mask_by, secret_list, values_by, Values};

/// The values of `models` as the whole text masks hold them, and their reach.
fn held(models: &[&str]) -> (Values, usize) {
    let models: Vec<String> = models.iter().map(|m| m.to_string()).collect();
    let list = secret_list(std::iter::empty(), &models).whole;
    let values = values_by(&list, &build);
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
            let n = 1 + numbers.below(60);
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
    let chain = format!("before\n{}\n{ONE}\n", SPREAD.repeat(40));
    assert_eq!(read(&values, reach, 16, 1024, &chain), "before\n***");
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
    let pass = SPREAD.len() * (SPREAD.len().div_ceil(3) + 1);
    assert_eq!(reach, SPREAD.len() + steps.len() * pass);
    assert_eq!(held(&["two lines\nwith a * in"]).1, usize::MAX);
}
