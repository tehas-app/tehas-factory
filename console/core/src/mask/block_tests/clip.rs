//! A line an entry's clip cut, and the clip's mark, keep a key's run going
//! when the key is read back from the console's file.

use super::*;

#[test]
fn a_line_cut_before_a_clip_mark_keeps_the_key_hidden_in_every_window() {
    let body = made_body(&[], 12, 64, 21);
    let bare = setup(&[], &[]);
    for cut in [1, 10, 40] {
        for end in ["", "*", "**"] {
            let clipped = format!("{}\n{}{end}\n[...]", body[..5].join("\n"), &body[5][..cut]);
            let entries = [clipped, body[6..].join("\n"), "done".to_string()];
            every_window_hidden(&bare, &entries, &strs(&body), &format!("{cut} {end:?}"));
        }
    }
}
