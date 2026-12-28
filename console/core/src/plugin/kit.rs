//! The kit: what a provider plugin brings into the container. The files
//! under `dist/kit/`: `kit.json` names the programs it ships, the tools
//! it fetches by address and hash at the image build, the name git sends
//! with the token, and the prefixes of the provider's own variables.
//! The parse is compiled-neutral: [`Kit::check_program`] reads a
//! program's bytes, [`Kit::check_names`] the entry's `kit_names`.

use super::shown;
use crate::grammar::is_hex;
use crate::settings::plugins::is_url;
use serde::Deserialize;
use tehas_plugin_manifest::shapes::is_kit_name;

/// The most bytes `kit.json` may be.
const FILE_MAX: usize = 16 * 1024;
/// The most programs, and the most tools.
const LIST_MAX: usize = 4;
/// The most environment prefixes.
const PREFIXES_MAX: usize = 8;
/// The most bytes one program file may be. No binary rides in the
/// package: it comes as a tool, by address and hash.
pub const PROGRAM_MAX: usize = 256 * 1024;
/// The shebangs a program file may start with.
const SHEBANGS: [&str; 2] = ["#!/bin/sh", "#!/usr/bin/env bash"];
/// Prefixes a kit may neither name nor begin with: none of ours.
const REFUSED: &str = "TEHAS_ INDUSTRY_ MW_ PI_ GIT_ LD_ DOCKER_ XDG_";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub name: String,
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub name: String,
    pub url: String,
    pub sha256: String,
    /// The plain relative path of the program inside the archive.
    pub member: String,
}

/// The kit of a provider plugin, as its `kit.json` states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kit {
    pub programs: Vec<Program>,
    pub tools: Vec<Tool>,
    /// The name git sends with the token, when the kit names one.
    pub git_user: Option<String>,
    /// The prefixes of the provider's credential variables.
    pub env_prefixes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    kit: u64,
    programs: Option<Vec<Program>>,
    tools: Option<Vec<Tool>>,
    git_user: Option<String>,
    env_prefixes: Vec<String>,
}

impl Kit {
    /// The kit of `bytes`, the whole of a package's `dist/kit/kit.json`.
    pub fn parse(bytes: &[u8]) -> Result<Kit, String> {
        if bytes.len() > FILE_MAX {
            let n = bytes.len();
            return Err(format!("the kit file is {n} bytes, over {FILE_MAX}"));
        }
        let file: File = serde_json::from_slice(bytes)
            .map_err(|e| format!("the kit does not read: {}", shown(&e.to_string(), false)))?;
        if file.kit != 1 {
            return Err(format!("the kit's version is {}, not 1", file.kit));
        }
        let programs = file.programs.unwrap_or_default();
        let tools = file.tools.unwrap_or_default();
        held_count("programs", programs.len())?;
        held_count("tools", tools.len())?;
        for p in &programs {
            kit_name(&p.name, "program")?;
            let want = path_of(&p.name);
            if p.path != want {
                let (have, want) = (shown(&p.path, false), shown(&want, false));
                return Err(format!("the program's path is {have}, expected {want}"));
            }
            held_hash("program", &p.name, &p.sha256)?;
        }
        for t in &tools {
            kit_name(&t.name, "tool")?;
            if !is_url(&t.url) {
                let (at, why) = (shown(&t.name, false), shown(&t.url, false));
                return Err(format!("the tool {at}'s url is no https address: {why}"));
            }
            held_hash("tool", &t.name, &t.sha256)?;
            if !is_member(&t.member) {
                let (at, why) = (shown(&t.name, false), shown(&t.member, false));
                return Err(format!("the tool {at}'s member is no plain path: {why}"));
            }
        }
        let names = names_of(&programs, &tools);
        for (i, n) in names.iter().enumerate() {
            if names[..i].contains(n) {
                return Err(format!("the kit names {n} twice"));
            }
        }
        if let Some(u) = &file.git_user {
            if !is_git_user(u) {
                let at = shown(u, false);
                return Err(format!("the kit's git user {at} is no name git may send"));
            }
        }
        held_prefixes(&file.env_prefixes)?;
        Ok(Kit {
            programs,
            tools,
            git_user: file.git_user,
            env_prefixes: file.env_prefixes,
        })
    }

    /// Why the kit's names are not exactly the vetted entry's
    /// `kit_names`, no more and no fewer, or Ok. The order is nothing.
    pub fn check_names(&self, kit_names: &[String]) -> Result<(), String> {
        let mut mine = names_of(&self.programs, &self.tools);
        mine.sort_unstable();
        let mut theirs: Vec<&str> = kit_names.iter().map(String::as_str).collect();
        theirs.sort_unstable();
        if mine != theirs {
            let have = shown(&mine.join(" "), false);
            let want = shown(&theirs.join(" "), false);
            return Err(format!("the kit names {have}, the entry names {want}"));
        }
        Ok(())
    }

    /// Why the bytes of `name` are no program file of this kit, or Ok:
    /// the kit must name it, the file must fit [`PROGRAM_MAX`] and start
    /// with one of [`SHEBANGS`].
    pub fn check_program(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let at = shown(name, false);
        if !self.programs.iter().any(|p| p.name == name) {
            return Err(format!("the kit names no program {at}"));
        }
        if bytes.len() > PROGRAM_MAX {
            let n = bytes.len();
            return Err(format!("the program {at} is {n} bytes, over {PROGRAM_MAX}"));
        }
        if !SHEBANGS.iter().any(|s| bytes.starts_with(s.as_bytes())) {
            return Err(format!("the program {at} starts with no shebang of ours"));
        }
        Ok(())
    }
}

fn names_of<'a>(programs: &'a [Program], tools: &'a [Tool]) -> Vec<&'a str> {
    let mut v: Vec<&str> = programs.iter().map(|p| p.name.as_str()).collect();
    v.extend(tools.iter().map(|t| t.name.as_str()));
    v
}

/// The place a program of `name` must name: `dist/kit/bin/<name>`.
fn path_of(name: &str) -> String {
    format!("dist/kit/bin/{name}")
}

fn held_count(what: &str, n: usize) -> Result<(), String> {
    if n > LIST_MAX {
        return Err(format!("the kit names {n} {what}, at most {LIST_MAX}"));
    }
    Ok(())
}

fn held_hash(what: &str, name: &str, sha: &str) -> Result<(), String> {
    if !is_hex(sha, 64, 64) {
        let (at, why) = (shown(name, false), shown(sha, false));
        return Err(format!("the {what} {at}'s hash is no 64 hex digits: {why}"));
    }
    Ok(())
}

fn held_prefixes(prefixes: &[String]) -> Result<(), String> {
    if prefixes.len() > PREFIXES_MAX {
        let n = prefixes.len();
        return Err(format!(
            "the kit names {n} environment prefixes, at most {PREFIXES_MAX}"
        ));
    }
    for prefix in prefixes {
        let at = shown(prefix, false);
        // Ours first, so a setting of ours is refused as that even when its shape is wrong.
        if REFUSED.split(' ').any(|r| prefix.starts_with(r)) {
            return Err(format!("the kit may not take a setting of ours: {at}"));
        }
        if !is_prefix(prefix) {
            return Err(format!("the kit names no environment prefix: {at}"));
        }
    }
    Ok(())
}

/// Why `word` is no kit name: the entry's kit names hold the same rule.
fn kit_name(word: &str, what: &str) -> Result<(), String> {
    if is_kit_name(word) {
        return Ok(());
    }
    let at = shown(word, false);
    Err(format!(
        "the kit's {what} name {at} is no kit name: a-z first, then a-z 0-9 -"
    ))
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')
}

/// A member of an archive: a plain relative path with no empty part and
/// no `.` or `..`.
fn is_member(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('/')
        && !s.ends_with('/')
        && s.split('/')
            .all(|p| !p.is_empty() && p != "." && p != ".." && p.bytes().all(plain))
}

/// The name git sends with the token: 1 to 64 characters of `A-Z`,
/// `a-z`, `0-9`, dot, underscore and hyphen.
fn is_git_user(s: &str) -> bool {
    (1..=64).contains(&s.chars().count()) && s.bytes().all(plain)
}

/// An environment prefix: a letter `A-Z`, then `A-Z` and digits, and a
/// trailing underscore.
fn is_prefix(s: &str) -> bool {
    match s.strip_suffix('_') {
        Some(body) => {
            !body.is_empty()
                && body
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H1: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const H2: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    const URL: &str = "https://d.example/forge.tgz";

    fn program(name: &str) -> String {
        let path = path_of(name);
        format!(r#"{{"name":"{name}","path":"{path}","sha256":"{H1}"}}"#)
    }
    fn tool_json(name: &str, url: &str, member: &str) -> String {
        format!(r#"{{"name":"{name}","url":"{url}","sha256":"{H2}","member":"{member}"}}"#)
    }
    fn env(list: impl AsRef<str>) -> String {
        format!(r#""env_prefixes":[{}]"#, list.as_ref())
    }
    fn with_programs(list: impl AsRef<str>) -> Vec<String> {
        vec![format!(r#""programs":[{}]"#, list.as_ref()), env("\"A_\"")]
    }
    fn with_tools(list: impl AsRef<str>) -> Vec<String> {
        vec![format!(r#""tools":[{}]"#, list.as_ref()), env("\"A_\"")]
    }
    fn many(n: usize, f: fn(&str) -> String) -> String {
        let v: Vec<String> = (0..n).map(|i| f(&format!("t{i}"))).collect();
        v.join(",")
    }
    fn kit_json(parts: Vec<String>) -> String {
        let tail: String = parts.iter().map(|p| format!(",{p}")).collect();
        format!(r#"{{"kit":1{tail}}}"#)
    }
    fn full_json() -> String {
        let tool = tool_json("forge", URL, "forge-2.1/bin/forge");
        let ps = format!(r#""programs":[{}]"#, program("scm"));
        let ts = format!(r#""tools":[{tool}]"#);
        let git = r#""git_user":"bot-token""#.to_string();
        kit_json(vec![ps, ts, git, env(r#""FORGE_","SCM_""#)])
    }
    fn full() -> Kit {
        Kit::parse(full_json().as_bytes()).expect("the whole shape reads")
    }
    /// The kit of these fields is refused, the reason naming `word`.
    fn refused(parts: Vec<String>, word: &str) {
        let why = Kit::parse(kit_json(parts).as_bytes()).expect_err("refused");
        assert!(why.contains(word), "{why}");
    }

    #[test]
    fn the_whole_shape_parses_to_the_held_figures() {
        let k = full();
        assert_eq!(k.programs[0].name, "scm");
        assert_eq!(k.programs[0].path, path_of("scm"));
        assert_eq!(k.programs[0].sha256, H1);
        assert_eq!(k.tools[0].name, "forge");
        assert_eq!(k.tools[0].url, URL);
        assert_eq!(k.tools[0].sha256, H2);
        assert_eq!(k.tools[0].member, "forge-2.1/bin/forge");
        assert_eq!(k.git_user.as_deref(), Some("bot-token"));
        assert_eq!(k.env_prefixes, ["FORGE_", "SCM_"]);
    }

    #[test]
    fn a_kit_with_the_lists_absent_is_accepted() {
        let k = Kit::parse(br#"{"kit":1,"env_prefixes":[]}"#)
            .expect("a plugin with no forge command line");
        assert!(k.programs.is_empty() && k.tools.is_empty() && k.git_user.is_none());
        let empty = vec![
            r#""programs":[]"#.to_string(),
            r#""tools":[]"#.to_string(),
            env(""),
        ];
        Kit::parse(kit_json(empty).as_bytes()).expect("the empty lists read as nothing too");
    }

    #[test]
    fn a_wrong_version_is_refused() {
        for (bytes, word) in [
            (r#"{"kit":2,"env_prefixes":[]}"#, "not 1"),
            (r#"{"env_prefixes":[]}"#, "kit"),
            (r#"{"kit":"1","env_prefixes":[]}"#, "does not read"),
        ] {
            let why = Kit::parse(bytes.as_bytes()).expect_err("no version 1");
            assert!(why.contains(word), "{why}");
        }
    }

    #[test]
    fn a_fifth_program_and_a_fifth_tool_are_refused() {
        refused(with_programs(many(5, program)), "at most 4");
        let five = many(5, |n| tool_json(n, URL, "x/forge"));
        refused(with_tools(five), "at most 4");
        let four = kit_json(with_programs(many(4, program)));
        Kit::parse(four.as_bytes()).expect("four programs are the bound and pass");
    }

    #[test]
    fn a_bad_name_is_refused() {
        for bad in ["", "Gh", "a_b", "1x", &"a".repeat(33)] {
            refused(with_programs(program(bad)), "no kit name");
        }
    }

    #[test]
    fn a_path_outside_dist_kit_bin_is_refused() {
        for bad in [
            "dist/bin/scm",
            "dist/kit/scm",
            "dist/kit/bin/other",
            "/etc/scm",
        ] {
            let one = format!(r#"{{"name":"scm","path":"{bad}","sha256":"{H1}"}}"#);
            refused(with_programs(one), "path");
        }
    }

    #[test]
    fn a_missing_shebang_is_refused() {
        let k = full();
        let why = k
            .check_program("scm", b"echo hi")
            .expect_err("not a program file");
        assert!(why.contains("shebang"));
        k.check_program("scm", b"#!/bin/sh\necho hi\n")
            .expect("the sh shebang");
        k.check_program("scm", b"#!/usr/bin/env bash\n")
            .expect("the bash shebang");
        let why = k
            .check_program("forge", b"#!/bin/sh\n")
            .expect_err("a tool is no program");
        assert!(why.contains("no program"));
    }

    #[test]
    fn a_too_large_program_is_refused() {
        let k = full();
        let big = vec![b'a'; PROGRAM_MAX + 1];
        let why = k.check_program("scm", &big).unwrap_err();
        assert!(why.contains("over 262144"));
        let mut fit = b"#!/bin/sh\n".to_vec();
        fit.extend_from_slice(&vec![b'a'; PROGRAM_MAX - 10]);
        k.check_program("scm", &fit)
            .expect("the bound itself passes");
    }

    #[test]
    fn an_http_url_is_refused() {
        let one = tool_json("forge", "http://d.example/forge.tgz", "forge/bin/forge");
        refused(with_tools(one), "url");
    }

    #[test]
    fn a_query_in_a_url_is_refused() {
        for bad in [
            "https://d.example/forge.tgz?sig=1",
            "https://u@d.example/forge.tgz",
        ] {
            refused(
                with_tools(tool_json("forge", bad, "forge/bin/forge")),
                "url",
            );
        }
    }

    #[test]
    fn a_member_with_a_parent_is_refused() {
        for bad in ["../f", "f/../g/f", "/usr/f", "f//f", "./f", "f/", ""] {
            refused(with_tools(tool_json("forge", URL, bad)), "member");
        }
    }

    #[test]
    fn a_bad_git_user_is_refused() {
        for bad in ["bot token", "bot/token", &"u".repeat(65), ""] {
            let mut parts = with_programs(program("scm"));
            parts.insert(1, format!(r#""git_user":"{bad}""#));
            refused(parts, "git user");
        }
        let mut parts = with_programs(program("scm"));
        parts.insert(1, r#""git_user":"x-access.token_1""#.to_string());
        Kit::parse(kit_json(parts).as_bytes()).expect("the name shape git may send");
    }

    #[test]
    fn a_refused_environment_prefix_is_refused() {
        for bad in REFUSED
            .split(' ')
            .chain(["TEHAS_READ_ONLY_", "TEHAS_PLUGIN_GRANTS_SCM_"])
        {
            refused(vec![env(format!(r#""{bad}""#))], "a setting of ours");
        }
        // A prefix that only looks like one of ours names no setting of ours.
        let near = kit_json(vec![env(r#""TEH_","TEHASX_","PILOT_""#)]);
        Kit::parse(near.as_bytes()).expect("near misses are the provider's own");
        for bad in ["FORGE", "forge_", "A", "_X", "A-B_"] {
            refused(vec![env(format!(r#""{bad}""#))], "no environment prefix");
        }
        // A text whose last character is of several bytes refuses, it does not
        // panic on the cut; the empty text too.
        for bad in ["FORGE\u{e9}", "FORGE\u{1f600}", "FORGÉ_", "FORGÉ"] {
            refused(vec![env(format!(r#""{bad}""#))], "no environment prefix");
        }
        refused(vec![env(r#""""#)], "no environment prefix");
        let pile = |n| many(n, |t| format!("\"{}_\"", t.to_uppercase()));
        refused(vec![env(pile(9))], "at most 8");
        let ok = kit_json(vec![env(pile(8))]);
        Kit::parse(ok.as_bytes()).expect("eight prefixes are the bound and pass");
    }

    #[test]
    fn unknown_keys_are_refused() {
        refused(vec![r#""feed":1"#.to_string(), env("[]")], "feed");
        let mode =
            format!(r#"{{"name":"scm","path":"dist/kit/bin/scm","sha256":"{H1}","mode":"755"}}"#);
        refused(with_programs(mode), "mode");
        let user = tool_json("forge", URL, "forge");
        let one = user.replace(r#""member""#, r#""user":"root","member""#);
        refused(with_tools(one), "user");
        refused(vec![], "env_prefixes");
    }

    #[test]
    fn the_oversize_file_is_refused() {
        let mut big = kit_json(vec![env("\"A_\"")]);
        big.push_str(&" ".repeat(FILE_MAX));
        let why = Kit::parse(big.as_bytes()).unwrap_err();
        assert!(why.contains("over 16384"));
        let mut fit = kit_json(vec![env("\"A_\"")]);
        fit.push_str(&" ".repeat(FILE_MAX - fit.len()));
        Kit::parse(fit.as_bytes()).expect("the bound itself passes");
    }

    #[test]
    fn the_names_are_exactly_the_entry_s() {
        let k = full();
        k.check_names(&["scm".into(), "forge".into()])
            .expect("the two names the entry holds");
        k.check_names(&["forge".into(), "scm".into()])
            .expect("the order is nothing");
        let gone = k.check_names(&["scm".into()]).unwrap_err();
        assert!(gone.contains("forge"), "a dropped name is refused: {gone}");
        let three = vec!["scm".to_string(), "forge".to_string(), "extra".to_string()];
        let more = k.check_names(&three).unwrap_err();
        assert!(more.contains("extra"), "a name the kit lacks: {more}");
        let bare = Kit::parse(br#"{"kit":1,"env_prefixes":[]}"#).expect("a kit with no lists");
        bare.check_names(&[]).expect("no names on either side");
        let named = bare.check_names(&["scm".into()]).is_err();
        assert!(named, "the entry names one");
        let twice = format!("{},{}", program("scm"), program("scm"));
        refused(with_programs(twice), "twice");
    }
}
