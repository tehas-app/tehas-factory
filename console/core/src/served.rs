//! The last look at a text that anyone is served: the files of `live/`. A path of
//! the host in one has the name of the account, and any of them can hold a text that
//! some program made for a person on the host. So the writers of those files pass
//! what they write through here.

use std::path::{Path, PathBuf};

/// What the mask writes in place of a secret.
const MASKED: &str = "***";

/// The home of the account that this program runs for: HOME, else what the system has
/// for the account. Who writes a console file and who reads it both ask here.
pub fn account() -> Option<PathBuf> {
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty())
}

/// The folders of this host that no served text names, each with what stands in its
/// place.
pub struct Folders(Vec<(String, &'static str)>);

impl Folders {
    /// Of the factory at `home`, for the account whose home is `account`. The folder
    /// that a link leads to counts too.
    pub fn of(home: &Path, account: Option<&Path>) -> Folders {
        let mut all: Vec<(PathBuf, &'static str)> = Vec::new();
        let named = [(account, "~"), (Some(home), "~/tehas")];
        for (folder, name) in named {
            let Some(folder) = folder else { continue };
            all.push((folder.to_path_buf(), name));
            all.extend(folder.canonicalize().ok().map(|real| (real, name)));
        }
        let is_named =
            |folder: &str| folder.starts_with('/') && !folder.trim_matches('/').is_empty();
        let mut all: Vec<(String, &str)> = (all.into_iter())
            .map(|(folder, name)| (folder.to_string_lossy().into_owned(), name))
            .map(|(folder, name)| (folder.trim_end_matches('/').to_string(), name))
            .filter(|(folder, _)| is_named(folder))
            .collect();
        // The longest first: the factory's folder before the home that it stands in.
        all.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.cmp(b)));
        all.dedup();
        Folders(all)
    }

    /// Of the factory that the file `served` is of, `<home>/live/<name>`, for the
    /// account that runs this program.
    pub fn of_file(served: &Path) -> Folders {
        let home = served.parent().and_then(Path::parent);
        Folders::of_this_run(home.unwrap_or(Path::new("")))
    }

    /// Of the factory at `home`, for the account that runs this program.
    pub fn of_this_run(home: &Path) -> Folders {
        Folders::of(home, account().as_deref())
    }

    /// Of the factory and the account that this program runs for, as far as its
    /// environment names them.
    pub fn of_env() -> Folders {
        let home = crate::home::Home::of_host();
        Folders::of_this_run(home.as_ref().map_or(Path::new(""), |home| home.root()))
    }

    /// The other forms in which a served file can hold `value`, a secret with such a
    /// folder in it, or with the end of one at its front: who wrote the file did not
    /// know the secret, and wrote the folder in its shape or as `~`. None for a value
    /// that is the folder alone.
    pub fn forms_in_files(&self, value: &str) -> Vec<String> {
        // What stands behind `folder` at the front of the value, its slashes written as a
        // text can have them; nothing for a value that is the folder alone.
        let behind = |folder: &str| {
            let along = Along::of(folder, value);
            let after = &value[along.text..];
            let is_there = along.folder == folder.len();
            (is_there, after.trim_matches(['/', '\\']).is_empty(), after)
        };
        let is_alone = |(folder, _): &(String, _)| matches!(behind(folder), (true, true, _));
        let mut forms = Vec::new();
        if !self.0.iter().any(is_alone) {
            forms.extend([self.in_shape(value), self.hidden(value)]);
        }
        for (folder, _) in &self.0 {
            for (at, _) in folder.char_indices().skip(1) {
                let (front, end) = folder.split_at(at);
                let (is_there, is_alone, after) = behind(end);
                if is_there && !is_alone && !goes_on(after) {
                    let whole = format!("{front}{value}");
                    let shaped = self
                        .in_shape(&whole)
                        .chars()
                        .skip(front.chars().count())
                        .collect();
                    forms.extend([shaped, self.hidden(&whole)]);
                }
            }
        }
        forms.retain(|form| form != value);
        forms.sort();
        forms.dedup();
        forms
    }

    /// `text` with no such folder in it, the text of a JSON file as well: a folder's
    /// name is looked for as JSON writes it too.
    pub fn hidden(&self, text: &str) -> String {
        self.replaced(text, false)
    }

    /// `text` with each such folder in its own shape: `x` for a letter, `0` for a
    /// digit, every other sign as it is. For the live console, whose reader looks at
    /// the length and the kind of what stands on a line.
    pub fn in_shape(&self, text: &str) -> String {
        self.replaced(text, true)
    }

    /// In one pass over `text`, so that nothing is looked for in what was put there.
    fn replaced(&self, text: &str, shaped: bool) -> String {
        let forms = self.0.iter().flat_map(|(folder, name)| {
            let json = serde_json::to_string(folder).unwrap_or_default();
            let json = json.trim_matches('"').to_string();
            [(folder.clone(), *name), (json, *name)]
        });
        // The longest stands first, and so it wins where two begin at one place.
        let forms: Vec<(String, &str)> = forms.collect();
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        // One look at each sign: what a tool printed can be long, and stranger's work.
        while let Some(at) = rest.find(['/', '*']) {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            // A secret that ends with a slash took the first sign of the folder with it.
            let is_cut = rest.starts_with(MASKED);
            if is_cut {
                out.push_str(MASKED);
                rest = &rest[MASKED.len()..];
            } else if rest.starts_with('*') {
                out.push('*');
                rest = &rest[1..];
                continue;
            }
            let from = usize::from(is_cut);
            let whole = forms.iter().find_map(|(folder, name)| {
                let along = Along::of(&folder[from..], rest);
                let is_there = along.folder == folder.len() - from
                    && !(is_cut && is_of_one_part(folder))
                    && is_whole(&out, folder, &rest[along.text..]);
                is_there.then_some((along, *name))
            });
            let found = whole.or_else(|| {
                let mut forms = forms.iter().filter(|_| !is_cut);
                forms.find_map(|(folder, name)| Some((cut_in_the_name(folder, rest)?, *name)))
            });
            if let Some((along, name)) = found {
                let slash = "\\".repeat(along.escapes) + "/";
                if shaped {
                    out.extend(rest[..along.text].chars().map(shape));
                } else {
                    // The first slash is written as the others are.
                    if along.escapes > 0 && !is_cut {
                        out.truncate(out.trim_end_matches('\\').len());
                    }
                    out.push_str(&name[from..].replace('/', &slash));
                }
                rest = &rest[along.text..];
            } else if !is_cut {
                out.push('/');
                rest = &rest[1..];
            }
        }
        out.push_str(rest);
        out
    }
}

/// How far a text goes along with a folder, in bytes of each, where a slash of the
/// folder can stand behind backslashes in the text: a JSON text may write it so, and a
/// JSON text in a string of another one doubles them.
#[derive(Clone, Copy, Default)]
struct Along {
    folder: usize,
    text: usize,
    /// The backslashes before the first slash that has any.
    escapes: usize,
}

impl Along {
    fn of(folder: &str, text: &str) -> Along {
        let mut along = Along::default();
        for sign in folder.chars() {
            let rest = &text[along.text..];
            let plain = match sign {
                '/' => rest.trim_start_matches('\\'),
                _ => rest,
            };
            if !plain.starts_with(sign) {
                break;
            }
            let escapes = rest.len() - plain.len();
            if along.escapes == 0 {
                along.escapes = escapes;
            }
            along.folder += sign.len_utf8();
            along.text += escapes + sign.len_utf8();
        }
        along
    }
}

fn shape(c: char) -> char {
    match c {
        c if c.is_ascii_digit() => '0',
        c if c.is_ascii_alphabetic() => 'x',
        c if c.is_alphanumeric() => '_',
        c => c,
    }
}

/// Does a name go on before a folder that stands behind `before`? In a JSON text the
/// letter of an escape, as in `\n/root`, is no part of a name.
fn is_inside_a_name(before: &str) -> bool {
    let mut back = before.chars().rev();
    let Some(last) = back.next() else {
        return false;
    };
    let is_escape = "nrtbf".contains(last) && back.take_while(|c| *c == '\\').count() % 2 == 1;
    // `https:/` and then `/root`: the host of an address.
    before.ends_with(":/")
        || !is_escape && (last.is_alphanumeric() || matches!(last, '_' | '-' | '.'))
}

/// Whether `folder`, which stands between `before` and `after`, is the folder and not
/// the front of a longer name: `/home/bo` is no part of `/home/bob`. A folder of one
/// part, such as `/root`, can also be a piece of an address,
/// `https://example.com/root/x`, and is none there.
fn is_whole(before: &str, folder: &str, after: &str) -> bool {
    !goes_on(after) && !(is_of_one_part(folder) && is_inside_a_name(before))
}

/// How much of `folder` stands at the front of `text`, where the text was cut to a
/// length inside the last name of it: many programs cut a reason before it comes here,
/// and what is left of the name is no folder any more. Not where a path goes on behind
/// it, which is that of another folder, and not of a folder of one part.
fn cut_in_the_name(folder: &str, text: &str) -> Option<Along> {
    let name_at = folder.rfind('/').filter(|at| *at > 0)? + 1;
    let along = Along::of(folder, text);
    let after = &text[along.text..];
    let goes_deeper = after.trim_start_matches('\\').starts_with('/');
    let is_cut = along.folder > name_at && along.folder < folder.len();
    (is_cut && !goes_on(after) && !goes_deeper).then_some(along)
}

/// Whether `after` goes on with the name before it.
fn goes_on(after: &str) -> bool {
    (after.chars().next()).is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}

fn is_of_one_part(folder: &str) -> bool {
    folder.rfind('/') == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The harm: a page that anyone can open has the name of the account.
    #[test]
    fn a_text_names_no_folder_of_the_account_or_the_factory() {
        let of = |home: &str, account: &str| Folders::of(Path::new(home), Some(Path::new(account)));
        let usual = of("/home/bo/tehas", "/home/bo");
        for (text, want) in [
            (
                "could not read /home/bo/tehas/items/a.json: no",
                "could not read ~/tehas/items/a.json: no",
            ),
            ("(/home/bo)", "(~)"),
            ("/home/bo/.config and /home/bo/x", "~/.config and ~/x"),
            (r#"{"a":"/home/bo/tehas"}"#, r#"{"a":"~/tehas"}"#),
            ("/home/bob/x and /home/bo-2", "/home/bob/x and /home/bo-2"),
            ("/home/bo. Then", "~. Then"),
            ("/home/bo/tehas2/x //home/bo/y", "~/tehas2/x /~/y"),
            (
                "***home/bo/x ***home/bob ******",
                "***/x ***home/bob ******",
            ),
            ("no path", "no path"),
        ] {
            assert_eq!(usual.hidden(text), want);
        }
        let apart = of("/srv/factory/", "/home/bo/");
        assert_eq!(
            apart.hidden("/srv/factory/items /home/bo/x"),
            "~/tehas/items ~/x"
        );
        let odd = of("/home/b\"o/tehas", "/home/b\"o");
        assert_eq!(odd.hidden(r#"{"a":"/home/b\"o/x"}"#), r#"{"a":"~/x"}"#);
    }

    /// The harm: a line of the console is no longer what its reader takes it for.
    #[test]
    fn a_folder_in_its_shape_has_each_sign_of_its_kind() {
        let folders = Folders::of(Path::new("/home/bo-7/tehas"), Some(Path::new("/home/bo-7")));
        let text = "/home/bo-7/PASSWORD=*** end\n/home/bo-7/tehas/work/w /home/bo-71";
        let shaped = folders.in_shape(text);
        assert_eq!(
            shaped,
            "/xxxx/xx-0/PASSWORD=*** end\n/xxxx/xx-0/xxxxx/work/w /home/bo-71"
        );
        assert_eq!(shaped.len(), text.len());
        assert_eq!(folders.in_shape("***home/bo-7/a"), "***xxxx/xx-0/a");
        // A letter that is no ASCII letter stays none, one sign for one.
        let odd = Folders::of(Path::new("/srv/f"), Some(Path::new("/home/Zoé-7")));
        assert_eq!(odd.in_shape("/home/Zoé-7/a"), "/xxxx/xx_-0/a");
    }

    /// The harm: a program that writes a slash as `\\/` in its JSON names the account, for
    /// the folder was looked for with plain slashes alone.
    #[test]
    fn a_home_written_with_escaped_slashes_is_hidden_too() {
        let of = |home: &str, account: &str| Folders::of(Path::new(home), Some(Path::new(account)));
        let folders = of("/home/bo-7/tehas", "/home/bo-7");
        for (text, want, shaped) in [
            (r"at \/home\/bo-7\/x", r"at ~\/x", r"at \/xxxx\/xx-0\/x"),
            (
                r"\/home\/bo-7\/tehas\/a",
                r"~\/tehas\/a",
                r"\/xxxx\/xx-0\/xxxxx\/a",
            ),
            (r"\\/home\\/bo-7\\/x", r"~\\/x", r"\\/xxxx\\/xx-0\\/x"),
            (r"***home\/bo-7\/x", r"***\/x", r"***xxxx\/xx-0\/x"),
            // Cut inside the name, and at its end.
            (r"\/home\/bo", r"~", r"\/xxxx\/xx"),
            (r#"\/home\/bo-7","#, r#"~","#, r#"\/xxxx\/xx-0","#),
            // Another account's, and a folder that is not the home.
            (
                r"\/home\/bo-71\/x",
                r"\/home\/bo-71\/x",
                r"\/home\/bo-71\/x",
            ),
            (r"\/home\/bo\/x", r"\/home\/bo\/x", r"\/home\/bo\/x"),
        ] {
            assert_eq!(folders.hidden(text), want, "{text}");
            assert_eq!(folders.in_shape(text), shaped, "{text}");
            assert_eq!(shaped.len(), text.len());
        }
        // What such a program printed, as a text in a JSON file, once and twice: the file
        // stays one that reads, and names the account in no reading.
        let mut said = r#"{"file":"\/home\/bo-7\/tehas\/a","in":"C:\\\/home\/bo-7"}"#.to_string();
        for _ in 0..3 {
            let served = folders.hidden(&said);
            let read = served.replace('\\', "");
            assert!(!read.contains("/home/bo"), "{said}: {served}");
            serde_json::from_str::<serde_json::Value>(&served).expect(&served);
            said = serde_json::json!({ "why": said }).to_string();
        }
    }

    /// The harm: a reason was cut to a length before it came here, inside the name of the
    /// account, and the rest of the name is served to anyone.
    #[test]
    fn a_home_that_a_cut_went_through_is_hidden_wherever_it_was_cut() {
        for (home, account) in [
            ("/home/account/tehas", "/home/account"),
            ("/srv/factory-of-account", "/home/Zoé-7bo"),
        ] {
            let folders = Folders::of(Path::new(home), Some(Path::new(account)));
            for folder in [home, account] {
                let text = format!("could not read {folder}/items: no");
                let cuts = text.char_indices().map(|(at, _)| at);
                for at in cuts.chain([text.len()]) {
                    for end in ["", "\"}", "…", "[...]", ") and more", "\n/tmp/x"] {
                        let served = folders.hidden(&format!("{}{end}", &text[..at]));
                        let (parent, name) = folder.rsplit_once('/').unwrap();
                        let first: String = name.chars().take(1).collect();
                        let left = format!("{parent}/{first}");
                        assert!(!served.contains(&left), "{at} {end:?}: {served}");
                        assert!(served.ends_with(end), "{at} {end:?}: {served}");
                    }
                }
            }
            // Another account's folder is another one.
            assert_eq!(
                folders.hidden("/home/acc/x /home/accounts"),
                "/home/acc/x /home/accounts"
            );
        }
    }

    /// The harm: an address in a served text leads nowhere, for a folder of one part
    /// was taken out of it.
    #[test]
    fn an_address_that_has_the_name_of_a_folder_of_one_part_stays() {
        let folders = Folders::of(Path::new("/tehas"), Some(Path::new("/root")));
        for (text, want) in [
            (
                "https://github.com/tehas/x and http://127.0.0.1:80/root/y",
                "https://github.com/tehas/x and http://127.0.0.1:80/root/y",
            ),
            ("a/root/b", "a/root/b"),
            ("https://tehas/x", "https://tehas/x"),
            // Nor is a piece of such a name looked for: it names nobody.
            ("/r /t /roo and /teh, /ro", "/r /t /roo and /teh, /ro"),
            (
                "/root/x (/tehas/items) file:///root",
                "~/x (~/tehas/items) file://~",
            ),
            (
                r#"{"a":"one\n/root/x\t/tehas"}"#,
                r#"{"a":"one\n~/x\t~/tehas"}"#,
            ),
            (r#"{"a":"b\\n/root/x"}"#, r#"{"a":"b\\n/root/x"}"#),
        ] {
            assert_eq!(folders.hidden(text), want);
        }
        let deep = Folders::of(Path::new("/home/bo/tehas"), Some(Path::new("/home/bo")));
        assert_eq!(deep.hidden("-I/home/bo/include"), "-I~/include");
    }

    /// The harm: what a tool printed holds the console up for half a minute. By the
    /// time on a processor, which other programs do not lengthen.
    #[test]
    fn the_time_grows_with_the_length_of_the_text_and_not_with_its_square() {
        let folders = Folders::of(Path::new("/home/bo/tehas"), Some(Path::new("/home/bo")));
        let on_a_processor = || {
            // Its count is brought up to date when the thread gives way.
            std::thread::yield_now();
            let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
            stat.split(' ').next().unwrap().parse::<u64>().unwrap()
        };
        for piece in [
            "/a",
            "a/home/bo",
            "*/",
            "\\\\n/",
            "***home/b",
            "/home/b ",
            "/home/bo/t",
        ] {
            let time = |len: usize| {
                let text = piece.repeat(len / piece.len());
                let once = || {
                    let from = on_a_processor();
                    std::hint::black_box(folders.in_shape(&text));
                    on_a_processor() - from
                };
                (0..3).map(|_| once()).min().unwrap().max(200_000)
            };
            let (short, long) = (time(1 << 16), time(1 << 20));
            // Sixteen times the text: 16 when it grows with the length, 256 with its
            // square. Under a fifth of a millisecond no time is told from another.
            assert!(long / short < 64, "{piece:?}: {short} ns, then {long} ns");
        }
    }

    /// The harm: `~` for each slash of every text.
    #[test]
    fn a_home_that_is_the_root_or_none_hides_nothing_else() {
        let text = "https://example.com/a /tmp/x";
        for account in ["", "/", "//", "relative"] {
            let folders = Folders::of(Path::new("/srv/t"), Some(Path::new(account)));
            assert_eq!(folders.hidden(text), text, "{account:?}");
        }
        assert_eq!(Folders::of(Path::new(""), None).hidden(text), text);
    }

    #[test]
    fn the_folder_behind_a_link_is_hidden_too() {
        let dir = crate::testdir::TestDir::new("served-link");
        let real = dir.join("disk/bo");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.join("bo");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let folders = Folders::of(&link.join("tehas"), Some(&link));
        let real = real.canonicalize().unwrap();
        let text = format!("{}/x {}/y", link.display(), real.display());
        assert_eq!(folders.hidden(&text), "~/x ~/y");
    }
}
