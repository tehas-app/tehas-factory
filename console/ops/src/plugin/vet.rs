//! The two checks of part 3 that run in the operator, asked the way
//! `tehas plugin test` asks its `test` mode: run `tehas-operator vet
//! <dir>`, read the one object it prints, and merge its answer into
//! vetting. The console links no wasmtime and no engine of its own
//! (plugin specification 2.0.0, part 3; the floating file's part 9, item
//! 3).
//!
//! The answer holds one entry per JavaScript file the operator read
//! (`parsed`, absent when the operator names that it holds no engine) and
//! one per module the manifest lists (`audited`), each with the sha256 of
//! the bytes the operator read. Vetting holds them to the bytes it
//! vetted: a file the operator did not answer, a file whose bytes differ,
//! and a file the engine or the audit refused are refusals, each naming
//! why. It fails closed: an operator that does not run, ends by a signal
//! or with a status of its own, or answers nothing that reads, is
//! vetting that did not run.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

use tehas_core::plugin::dist;
use tehas_core::plugin::manifest::Manifest;
use tehas_core::sum::sha256_hex;

/// What the operator's vetting said of a plugin's `dist/`: what to refuse,
/// and what it could not check, each with the why to say with it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// Each rule a file breaks, `<path>: <why>`.
    pub refusals: Vec<String>,
    /// What part 3 asks that was not checked, each with its why.
    pub left: Vec<(&'static str, String)>,
}

impl Said {
    /// Add the refusals to `refusals` and give out the left lines.
    pub fn merge(self, refusals: &mut Vec<String>) -> Vec<(&'static str, String)> {
        refusals.extend(self.refusals);
        self.left
    }
}

/// One file of the answer.
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
struct Entry {
    file: String,
    sha256: String,
    ok: bool,
    whys: Vec<String>,
}

/// The operator's answer, api 1. `engine` is there only when the operator
/// holds none, and names why.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Answer {
    api: u8,
    engine: Option<Engine>,
    parsed: Vec<Entry>,
    audited: Vec<Entry>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Engine {
    absent: String,
}

/// The answer as the schema of the mode holds it: version 1, each path a
/// plain name under `dist/`, ending in what its array holds.
fn read(text: &[u8]) -> Result<Answer, String> {
    // The derived reader takes a struct's values as a bare list too, and the
    // schema wants an object.
    if text.trim_ascii_start().first() != Some(&b'{') {
        return Err("no object".to_string());
    }
    let a: Answer = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    if a.api != 1 {
        return Err(format!("api {}", a.api));
    }
    let plain = |path: &str| {
        path.starts_with(dist::DIST)
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
            && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
    };
    let ends = |path: &str, at: usize, exts: &[&str]| {
        path.len() > at && exts.iter().any(|e| path.ends_with(e))
    };
    if let Some(t) = a
        .parsed
        .iter()
        .find(|e| !plain(&e.file) || !ends(&e.file, ".js".len(), &[".js", ".mjs"]))
    {
        return Err(format!("a parsed file {}", t.file));
    }
    if let Some(t) = a
        .audited
        .iter()
        .find(|e| !plain(&e.file) || !ends(&e.file, ".wasm".len(), &[".wasm"]))
    {
        return Err(format!("an audited file {}", t.file));
    }
    Ok(a)
}

/// What the operator's program at `program` made of the plugin in `dir`:
/// its answer, or the why that vetting did not run. Its error lines reach
/// standard error as it wrote them, as `test` lets them.
fn ask(program: &Path, dir: &Path) -> Result<Answer, String> {
    let out = match Command::new(program)
        .arg("vet")
        .arg(dir)
        .env_clear()
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(out) => out,
        Err(why) => return Err(format!("{} cannot run: {why}", program.display())),
    };
    let code = match out.status.code() {
        Some(0 | 1) => out.status.code(),
        Some(code) => return Err(format!("{} ended with {code}", program.display())),
        None => return Err(format!("{} was ended by a signal", program.display())),
    };
    let a = read(&out.stdout)
        .map_err(|why| format!("{} gave no answer that reads: {why}", program.display()))?;
    // The status must be the answer's own: an object that says nothing was
    // refused may not come from a run that ended refused, nor the reverse.
    let failed = a.parsed.iter().chain(&a.audited).filter(|e| !e.ok).count();
    if (failed == 0) != (code == Some(0)) {
        return Err(format!(
            "{} ended with {} for {failed} refused",
            program.display(),
            code.unwrap_or(1)
        ));
    }
    Ok(a)
}

/// What one array of the answer must cover: each file's path in the
/// repository and the sha256 of the bytes vetting read.
type Wants = Vec<(String, String)>;

/// The JavaScript files among `files`, and the modules the manifest lists
/// that are among them: what the answer must cover, each with the sha256
/// of the bytes vetting read.
fn expected(m: &Manifest, files: &[(String, Vec<u8>)]) -> (Wants, Wants) {
    let js: Wants = files
        .iter()
        .filter(|(p, _)| p.starts_with(dist::DIST) && (p.ends_with(".js") || p.ends_with(".mjs")))
        .map(|(p, b)| (p.clone(), sha256_hex(b)))
        .collect();
    let listed: BTreeSet<&str> = m
        .wasm
        .iter()
        .chain(m.view_wasm.iter())
        .map(|w| w.path.as_str())
        .chain(m.adapter.iter().map(|a| a.component.as_str()))
        .collect();
    let wasm: Wants = files
        .iter()
        .filter(|(p, _)| listed.contains(p.as_str()))
        .map(|(p, b)| (p.clone(), sha256_hex(b)))
        .collect();
    (js, wasm)
}

/// Merge one array of the answer into the refusals: every file vetting
/// read must be answered, with the bytes vetting read, kept; an entry for
/// a file vetting does not know is said too. `what` names the check in
/// each line.
fn merge(entries: &[Entry], want: &[(String, String)], what: &str, out: &mut Vec<String>) {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for e in entries {
        if !seen.insert(e.file.as_str()) {
            out.push(format!(
                "{}: {what}: the answer names it twice",
                super::quoted(&e.file)
            ));
            continue;
        }
        match want.iter().find(|(p, _)| p == &e.file) {
            None => out.push(format!(
                "{}: {what} answers for it, and vetting read no such file of dist/",
                super::quoted(&e.file)
            )),
            Some((_, sha)) if &e.sha256 != sha => {
                out.push(format!(
                    "{}: {what} read other bytes than vetting did",
                    super::quoted(&e.file)
                ));
            }
            Some(_) if !e.ok => {
                for why in &e.whys {
                    out.push(format!(
                        "{}: {what}: {}",
                        super::quoted(&e.file),
                        super::quoted(why)
                    ));
                }
                if e.whys.is_empty() {
                    out.push(format!(
                        "{}: {what} refused it with no why",
                        super::quoted(&e.file)
                    ));
                }
            }
            Some(_) => {}
        }
    }
    for (path, _) in want {
        if !seen.contains(path.as_str()) {
            out.push(format!(
                "{}: {what} answered nothing for it",
                super::quoted(path)
            ));
        }
    }
}

/// What the operator's program at `program` said of the `dist/` vetting
/// just read: `files` are the files of `dist/` as vetting read them, and
/// `dir` is the folder they stand in. None for `program` says there is no
/// operator beside this one, which leaves the two checks unchecked with
/// that why, as `tehas plugin test` names it when it cannot find itself.
pub fn vet(program: Option<&Path>, dir: &Path, m: &Manifest, files: &[(String, Vec<u8>)]) -> Said {
    let (js, wasm) = expected(m, files);
    if js.is_empty() && wasm.is_empty() {
        return Said::default();
    }
    let Some(program) = program else {
        let why = format!(
            "no {} beside this program, as tehas plugin test names when it cannot find itself",
            super::test::OPERATOR
        );
        return Said {
            refusals: Vec::new(),
            left: unchecked(&js, &wasm, why),
        };
    };
    match ask(program, dir) {
        Err(why) => Said {
            refusals: vec![format!("dist/: the operator's vetting did not run: {why}")],
            left: Vec::new(),
        },
        Ok(a) => {
            let mut out = Said::default();
            match &a.engine {
                None => merge(&a.parsed, &js, "the engine", &mut out.refusals),
                Some(e) => {
                    if !a.parsed.is_empty() {
                        out.refusals
                            .push("dist/: the answer holds parsed files and no engine".to_string());
                    }
                    if !js.is_empty() {
                        out.left.push((dist::NOT_PARSED, e.absent.clone()));
                    }
                }
            }
            // An answer that names a module vetting does not know, or
            // keeps silent on one it does, is caught by the merge.
            merge(&a.audited, &wasm, "part 1.1", &mut out.refusals);
            out
        }
    }
}

/// The two left lines, when there were files to check and none was.
fn unchecked(
    js: &[(String, String)],
    wasm: &[(String, String)],
    why: String,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if !js.is_empty() {
        out.push((dist::NOT_PARSED, why.clone()));
    }
    if !wasm.is_empty() {
        out.push((dist::NOT_AUDITED, why));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MAIN: &str = "export function run(c) { return c; }\n";
    const WASM: &[u8] = b"a module's bytes";

    /// The manifest of a plugin with one driver and one module.
    fn manifest() -> Manifest {
        let raw = json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
            "asks": [], "timeout": 60, "driver": "dist/driver/main.js",
            "wasm": {"score": {"path": "dist/wasm/score.wasm"}}
        })
        .to_string();
        tehas_core::plugin::manifest::read(raw.as_bytes(), "demo").unwrap()
    }

    /// The files vetting read: the driver and the module.
    fn files() -> Vec<(String, Vec<u8>)> {
        vec![
            ("dist/driver/main.js".to_string(), MAIN.as_bytes().to_vec()),
            ("dist/wasm/score.wasm".to_string(), WASM.to_vec()),
        ]
    }

    fn entry(file: &str, bytes: &[u8], ok: bool, whys: &[&str]) -> Entry {
        Entry {
            file: file.to_string(),
            sha256: sha256_hex(bytes),
            ok,
            whys: whys.iter().map(|w| w.to_string()).collect(),
        }
    }

    /// The kept answer: the engine parsed the driver, the audit kept the
    /// module.
    fn kept() -> String {
        json!({
            "api": 1,
            "parsed": [entry("dist/driver/main.js", MAIN.as_bytes(), true, &[])],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string()
    }

    /// The answer of an operator with no engine: the parse is none, and
    /// only the audit answers.
    fn no_engine() -> String {
        json!({
            "api": 1,
            "engine": {"absent": "the operator holds no engine yet"},
            "parsed": [],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string()
    }

    /// A stand in for the operator's program: a script that writes the
    /// words it was given, prints `answer` and ends with `code`.
    fn program(d: &Path, answer: &str, code: i32) -> std::path::PathBuf {
        let path = d.join(super::super::test::OPERATOR);
        std::fs::write(d.join("answer"), answer).unwrap();
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{dir}/args'\ncat '{dir}/answer'\nexit {code}\n",
            dir = d.display()
        );
        tehas_core::testing::write_exe(&path, script).unwrap();
        path
    }

    fn said(answer: &str, code: i32) -> Said {
        let d = tehas_core::testdir::TestDir::new("plugin-vet-program");
        let p = program(&d, answer, code);
        vet(Some(&p), &d, &manifest(), &files())
    }

    /// The kept answer adds nothing: no refusal, nothing left. Drop the
    /// merge and the emptiness itself goes red.
    #[test]
    fn a_kept_answer_adds_nothing_to_vetting() {
        let s = said(&kept(), 0);
        assert_eq!(s, Said::default());
        // The mode is asked the way test asks: `vet` and the folder.
        let d = tehas_core::testdir::TestDir::new("plugin-vet-args");
        let p = program(&d, &kept(), 0);
        vet(Some(&p), &d, &manifest(), &files());
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert_eq!(args, format!("vet\n{}\n", d.display()));
    }

    /// The audit must answer for the module the manifest lists: an answer
    /// that says nothing of it is vetting that did not run. Drop the
    /// audit's enforcement and this goes red, with no refusal at all.
    #[test]
    fn an_answer_that_names_no_module_refuses_the_folder() {
        let answer = json!({
            "api": 1,
            "parsed": [entry("dist/driver/main.js", MAIN.as_bytes(), true, &[])],
            "audited": [],
        })
        .to_string();
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["\"dist/wasm/score.wasm\": part 1.1 answered nothing for it"],
            "an answer silent on a listed module is vetting that did not check it"
        );
        // The same answer with its why named is refused as what it says.
        let answer = json!({
            "api": 1,
            "parsed": [entry("dist/driver/main.js", MAIN.as_bytes(), true, &[])],
            "audited": [{
                "file": "dist/wasm/score.wasm",
                "sha256": sha256_hex(WASM),
                "ok": false,
                "whys": ["has no name section: a stripped module is refused"],
            }],
        })
        .to_string();
        let s = said(&answer, 1);
        assert_eq!(
            s.refusals,
            ["\"dist/wasm/score.wasm\": part 1.1: \"has no name section: a stripped module is refus…\""]
        );
    }

    /// The bytes the operator read are held to the bytes vetting read:
    /// another file under the same name, or none at all, is refused.
    #[test]
    fn a_file_answered_with_other_bytes_or_not_at_all_is_refused() {
        let answer = json!({
            "api": 1,
            "parsed": [{
                "file": "dist/driver/main.js",
                "sha256": sha256_hex(b"other bytes entirely"),
                "ok": true,
                "whys": [],
            }],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string();
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["\"dist/driver/main.js\": the engine read other bytes than vetting did"]
        );

        let answer = json!({
            "api": 1,
            "parsed": [],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string();
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["\"dist/driver/main.js\": the engine answered nothing for it"]
        );
    }

    /// An entry for a file vetting read nowhere in `dist/` is said too,
    /// and a file named twice is said.
    #[test]
    fn an_entry_for_a_file_vetting_does_not_know_is_said() {
        let answer = json!({
            "api": 1,
            "parsed": [
                entry("dist/driver/main.js", MAIN.as_bytes(), true, &[]),
                entry("dist/driver/main.js", MAIN.as_bytes(), true, &[]),
            ],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string();
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["\"dist/driver/main.js\": the engine: the answer names it twice"]
        );

        let answer = json!({
            "api": 1,
            "parsed": [
                entry("dist/driver/main.js", MAIN.as_bytes(), true, &[]),
                entry("dist/other.js", b"", true, &[]),
            ],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string();
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["\"dist/other.js\": the engine answers for it, and vetting read no such file of dist/"]
        );
    }

    /// An entry that refuses a file names at least one why: one that
    /// refuses with no why is refused as an answer that cannot be said.
    #[test]
    fn a_refusal_without_a_why_is_refused_in_its_place() {
        let answer = json!({
            "api": 1,
            "parsed": [{
                "file": "dist/driver/main.js",
                "sha256": sha256_hex(MAIN.as_bytes()),
                "ok": false,
                "whys": [],
            }],
            "audited": [entry("dist/wasm/score.wasm", WASM, true, &[])],
        })
        .to_string();
        let s = said(&answer, 1);
        assert_eq!(
            s.refusals,
            ["\"dist/driver/main.js\": the engine refused it with no why"]
        );
    }

    /// An operator that does not run, ends oddly or answers nothing that
    /// reads is vetting that did not run: a refusal, never a silence.
    #[test]
    fn an_operator_that_cannot_answer_is_vetting_that_did_not_run() {
        for (answer, code, holds) in [
            ("{".to_string(), 0, "gave no answer that reads"),
            (r#"{"api":2,"parsed":[],"audited":[]}"#.to_string(), 1, "api 2"),
            (r#"{"api":1,"parsed":[],"audited":[],"more":1}"#.to_string(), 1, "gave no answer"),
            (r#"{"api":1,"parsed":[{"file":"../etc/x.js","sha256":"0","ok":true,"whys":[]}],"audited":[]}"#.to_string(), 1, "a parsed file"),
        ] {
            let s = said(&answer, code);
            assert_eq!(s.refusals.len(), 1, "{answer}");
            assert!(
                s.refusals[0].starts_with("dist/: the operator's vetting did not run: ")
                    && s.refusals[0].contains(holds),
                "{:?} for {holds}",
                s.refusals
            );
        }
    }

    /// The answer is an object. The kept answer's values as a bare list,
    /// which a struct's reader takes too, are no answer.
    #[test]
    fn a_list_of_the_answers_values_is_vetting_that_did_not_run() {
        let v: serde_json::Value = serde_json::from_str(&kept()).unwrap();
        for list in [
            json!([1, null, v["parsed"], v["audited"]]).to_string(),
            format!(" \n{}", json!([1, null, v["parsed"], v["audited"]])),
        ] {
            let s = said(&list, 0);
            assert_eq!(s.refusals.len(), 1, "{list}");
            assert!(
                s.refusals[0].starts_with("dist/: the operator's vetting did not run: ")
                    && s.refusals[0].ends_with("gave no answer that reads: no object"),
                "{:?}",
                s.refusals
            );
        }
        let s = said(&format!(" \t\r\n{}", kept()), 0);
        assert_eq!(s, Said::default(), "an object after spaces");
    }

    /// No operator beside this program leaves the two checks unchecked,
    /// each with the why, as `tehas plugin test` names it: nothing is
    /// refused, and nothing is passed on without a name.
    #[test]
    fn no_operator_leaves_the_two_checks_named_and_unchecked() {
        let s = vet(None, Path::new("/none"), &manifest(), &files());
        assert!(s.refusals.is_empty());
        assert_eq!(
            s.left.iter().map(|(l, _)| *l).collect::<Vec<_>>(),
            [dist::NOT_PARSED, dist::NOT_AUDITED]
        );
        assert!(s
            .left
            .iter()
            .all(|(_, why)| why.contains("tehas plugin test")));
    }

    /// An operator that holds no engine says so: the parse is left
    /// unchecked with its why, and the audit still answers.
    #[test]
    fn an_operator_without_an_engine_says_so_and_still_audits() {
        let s = said(&no_engine(), 0);
        assert_eq!(s.refusals, Vec::<String>::new());
        assert_eq!(
            s.left,
            [(
                dist::NOT_PARSED,
                "the operator holds no engine yet".to_string()
            )]
        );
        // An engine that says it holds none may not answer parses too.
        let answer = no_engine().replace(
            r#""parsed":[]"#,
            &format!(
                r#""parsed":[{}]"#,
                serde_json::to_string(&entry("dist/driver/main.js", MAIN.as_bytes(), true, &[],))
                    .unwrap()
            ),
        );
        let s = said(&answer, 0);
        assert_eq!(
            s.refusals,
            ["dist/: the answer holds parsed files and no engine"]
        );
    }

    /// A path and a why the operator answers show quoted, escaped and cut.
    #[test]
    fn what_the_operator_answers_is_shown_cut() {
        let long = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let want = vec![
            (
                "dist/driver/main.js".to_string(),
                sha256_hex(MAIN.as_bytes()),
            ),
            (format!("dist/{long}.js"), sha256_hex(b"1")),
        ];
        let mut out = Vec::new();
        merge(
            &[
                entry(&format!("dist/a{long}.js"), b"1", true, &[]),
                entry("dist/driver/main.js", MAIN.as_bytes(), false, &[&long]),
            ],
            &want,
            "the engine",
            &mut out,
        );
        let mut got: Vec<String> = out.iter().filter_map(|w| super::super::unruly(w)).collect();
        if out.len() != 3 {
            got.push(format!("{out:?}"));
        }
        assert!(got.is_empty(), "{got:#?}");
    }
}
