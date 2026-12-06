//! `tehas plugin check <dir>`: the rules `review` applies to a fetched commit,
//! applied to a plugin's folder on this machine (plugin specification 1.0.0,
//! "Commands"): the manifest, its skills' text and the Dockerfile's rules,
//! each ask known and not reserved, and its `dist/` vetted (plugin spec
//! 2.0.0, part 3). It reads no settings, runs no git or docker and reaches
//! no network, so it runs on a laptop as well as a host. What it does not
//! check, it names as left.

use super::prepare::{self, Reading};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path};
use tehas_core::plugin::build::MANIFEST;
use tehas_core::plugin::{dist, is_name};

/// What a check cannot see, said with every answer.
pub const LEFT: &str = "the bases' ONBUILD triggers: tehas plugin review and tehas update pull the bases and check them";

#[derive(Debug)]
pub struct Checked {
    pub dir: String,
    pub reading: Reading,
}

impl Checked {
    pub fn refusals(&self) -> &[String] {
        &self.reading.refusals
    }

    /// The answer of `--json`. It is written through a JSON value, so its
    /// keys print sorted as they always have.
    pub fn json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_value(self.answer()).map(|v| v.to_string())
    }

    fn answer(&self) -> Answer<'_> {
        let m = self.reading.manifest.as_ref();
        Answer {
            api: 1,
            dir: &self.dir,
            name: m.map(|m| m.name.as_str()),
            asks: m.map_or(&[], |m| m.asks.as_slice()),
            bases: &self.reading.bases,
            manifest_sha256: &self.reading.sha256,
            dist_sha256: self.reading.dist_sha256.as_deref(),
            refusals: &self.reading.refusals,
            left: std::iter::once(LEFT).chain(dist::LEFT).collect(),
        }
    }

    pub fn text(&self) -> Vec<String> {
        let mut out = Vec::new();
        match &self.reading.manifest {
            Some(m) => out.push(format!("{}: {} ({})", self.dir, m.name, m.label)),
            None => out.push(format!("{}: the manifest could not be read", self.dir)),
        }
        if let Some(m) = &self.reading.manifest {
            out.push(format!(
                "  asks: {}",
                if m.asks.is_empty() {
                    "nothing".to_string()
                } else {
                    m.asks.join(" ")
                }
            ));
        }
        for b in &self.reading.bases {
            out.push(format!("  base: {b}"));
        }
        if let Some(sha) = &self.reading.dist_sha256 {
            out.push(format!("  dist/: sha256 {sha}"));
        }
        if self.reading.refusals.is_empty() {
            out.push(
                "ok: the manifest, the skills, the Dockerfile and dist/ keep the rules".to_string(),
            );
        } else {
            out.push("refused:".to_string());
            out.extend(self.reading.refusals.iter().map(|r| format!("  {r}")));
        }
        out.extend(
            std::iter::once(LEFT)
                .chain(dist::LEFT)
                .map(|l| format!("not checked here: {l}")),
        );
        out
    }
}

/// What `tehas plugin check --json` answers.
#[derive(Debug, PartialEq, Serialize)]
struct Answer<'a> {
    api: u8,
    dir: &'a str,
    name: Option<&'a str>,
    asks: &'a [String],
    bases: &'a [String],
    manifest_sha256: &'a str,
    dist_sha256: Option<&'a str>,
    refusals: &'a [String],
    left: Vec<&'static str>,
}

/// A file of the folder by its path in the repository: a regular file,
/// reached through no link, of at most `max` bytes.
fn file_of(dir: &Path, path: &str, max: u64) -> Result<Option<Vec<u8>>, String> {
    let rel = Path::new(path);
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(format!("{path}: not a path in the repository"));
    }
    // Each folder on the way, and the file, must be what it says, not a link.
    let mut at = dir.to_path_buf();
    for part in rel.components() {
        at.push(part);
        match fs::symlink_metadata(&at) {
            Err(_) => return Ok(None),
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!("{path}: a link, which a commit's file is not"))
            }
            Ok(_) => {}
        }
    }
    let mut f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&at)
        .map_err(|e| format!("{path}: {e}"))?;
    let meta = f.metadata().map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{path} is not a file"));
    }
    if meta.len() > max {
        return Err(format!("{path} is over {max} bytes"));
    }
    let mut bytes = Vec::new();
    f.by_ref()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > max {
        return Err(format!("{path} is over {max} bytes"));
    }
    Ok(Some(bytes))
}

/// The paths under `dir`, by their path in the repository, links not
/// followed. A `.git` folder is not the commit's.
fn walk(dir: &Path, at: &str, out: &mut Vec<String>) -> std::io::Result<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = if at.is_empty() {
            name.clone()
        } else {
            format!("{at}/{name}")
        };
        let kind = e.file_type()?;
        if kind.is_dir() {
            if at.is_empty() && name == ".git" {
                continue;
            }
            walk(&e.path(), &path, out)?;
        }
        out.push(path);
    }
    Ok(())
}

/// Check the plugin in `dir`. Err: the folder holds no manifest that can be
/// read at all, with why.
pub fn check(dir: &Path) -> Result<Checked, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    // The name the manifest gives itself: a folder has no TEHAS_PLUGINS line.
    let name = file_of(
        dir,
        MANIFEST,
        tehas_core::plugin::manifest::BYTES_MAX as u64,
    )?
    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    .and_then(|v| v.get("name").and_then(Value::as_str).map(String::from))
    .filter(|n| is_name(n))
    .unwrap_or_else(|| "plugin".to_string());
    let shown = dir.display().to_string();
    let mut reading = {
        let mut file = |path: &str, max: u64| file_of(dir, path, max);
        prepare::reading(&mut file, &name, &shown, "the folder")?
    };
    let mut paths = Vec::new();
    walk(dir, "", &mut paths).map_err(|e| format!("{shown} could not be listed: {e}"))?;
    reading
        .refusals
        .extend(prepare::attributes_refusals(&paths));
    // A commit lists files alone; a folder lists its folders too.
    paths.retain(|p| !fs::symlink_metadata(dir.join(p)).is_ok_and(|m| m.is_dir()));
    let mut file = |path: &str, max: u64| file_of(dir, path, max);
    prepare::vet_dist(&mut reading, &mut file, &paths);
    Ok(Checked {
        dir: shown,
        reading,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::symlink;
    use tehas_core::testdir::TestDir;

    fn folder(name: &str, files: &[(&str, &str)]) -> TestDir {
        let d = TestDir::new(&format!("plugin-check-{name}"));
        for (path, text) in files {
            let p = d.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        d
    }

    /// A manifest the 2.2 reader reads. The Dockerfile is gone from the
    /// table, so a folder of 2.2 brings no build: what the check says now is
    /// the manifest's rules, the links and the .gitattributes files.
    fn manifest(asks: &str) -> String {
        format!(
            r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo", "asks": [{asks}]}}"#
        )
    }

    #[test]
    fn a_folder_that_keeps_the_rules_is_ok_and_says_what_it_did_not_check() {
        let d = folder("ok", &[("tehas-plugin.json", &manifest(r#""product""#))]);
        let c = check(&d).unwrap();
        assert!(c.refusals().is_empty(), "{:?}", c.refusals());
        let typed = c.answer();
        assert_eq!(typed.name, Some("demo"));
        assert_eq!(typed.asks, ["product"]);
        assert!(typed.bases.is_empty(), "a 2.2 folder builds no image");
        let text = c.json().unwrap();
        let j: serde_json::Value = serde_json::from_str(&text).unwrap();
        // The keys are sorted, as the value of the answer writes them.
        assert_eq!(text, j.to_string());
        assert!(
            text.starts_with(r#"{"api":1,"asks":["product"],"bases":[],"#),
            "{text}"
        );
        assert_eq!(j["name"], "demo");
        assert_eq!(j["left"][0], json!(LEFT));
        assert_eq!(
            j["dist_sha256"],
            tehas_core::plugin::dist::sha256(&[]),
            "a folder with no dist/ has the hash of an empty one"
        );
        let text = c.text();
        assert!(text.iter().any(|l| l.starts_with("ok:")), "{text:?}");
        assert!(text.last().unwrap().starts_with("not checked here:"));
    }

    #[test]
    fn each_rule_a_folder_breaks_is_said() {
        let d = folder(
            "refused",
            &[
                (
                    "tehas-plugin.json",
                    &manifest(r#""product", "gate:before:work""#),
                ),
                ("Dockerfile", "FROM node:22\nADD https://example.com/x /x\n"),
            ],
        );
        let r = check(&d).unwrap();
        let joined = r.refusals().join("\n");
        assert!(joined.contains("gate:before:work"), "{joined}");
        assert_eq!(r.text().iter().filter(|l| *l == "refused:").count(), 1);

        let d = folder("not-json", &[("tehas-plugin.json", "not json at all")]);
        let r = check(&d).unwrap();
        assert!(
            r.refusals()
                .iter()
                .all(|w| w.starts_with("tehas-plugin.json: ")),
            "{:?}",
            r.refusals()
        );
        assert!(!r.refusals().is_empty());

        let mut with_extra = manifest(r#""product""#);
        with_extra = with_extra.replace("\"asks\"", "\"kit\": true, \"asks\"");
        let d = folder("extra-field", &[("tehas-plugin.json", &with_extra)]);
        let r = check(&d).unwrap();
        assert!(
            r.refusals()
                .iter()
                .any(|w| w == "tehas-plugin.json: kit: no field of manifest version 2"),
            "{:?}",
            r.refusals()
        );
    }

    /// #4145: `tehas plugin check` refuses a `requires` it cannot parse or
    /// that names a part tehas does not know, and takes one it can.
    #[test]
    fn check_reads_what_a_plugin_requires() {
        let with = |requires: &str| {
            manifest(r#""product""#).replace(
                "\"asks\"",
                &format!("\"version\": \"0.1.0\", \"requires\": {requires}, \"asks\""),
            )
        };
        let d = folder(
            "requires-ok",
            &[(
                "tehas-plugin.json",
                &with(r#"{"tehas": "2.1", "industry": "2.1"}"#),
            )],
        );
        let r = check(&d).unwrap();
        assert!(r.refusals().is_empty(), "{:?}", r.refusals());
        let d = folder(
            "requires-unknown",
            &[("tehas-plugin.json", &with(r#"{"yokoten": "1.0"}"#))],
        );
        assert_eq!(
            check(&d).unwrap().refusals(),
            ["tehas-plugin.json: requires.yokoten: not a part tehas knows: tehas, industry or obeya"]
        );
        let d = folder(
            "requires-range",
            &[("tehas-plugin.json", &with(r#"{"tehas": ">=2.1"}"#))],
        );
        assert_eq!(
            check(&d).unwrap().refusals(),
            ["tehas-plugin.json: requires.tehas \">=2.1\": not <major>.<minor>, each a whole number of at most 9 digits and no leading zero"]
        );
    }

    #[test]
    fn a_folder_without_a_manifest_or_with_a_linked_file_is_refused() {
        let d = folder("empty", &[("README.md", "x")]);
        assert!(check(&d).unwrap_err().ends_with("has no tehas-plugin.json"));
        assert!(check(&d.join("README.md"))
            .unwrap_err()
            .ends_with("is not a folder"));

        // What the reader still reads is what must not be a link: a skill's
        // text, read through `file` at the pin, is refused as a link.
        let mut with_skill = manifest(r#""product", "skill:grill""#);
        with_skill = with_skill.replace(
            "\"asks\"",
            "\"skills\": [\"skills/grill/GRILL.md\"], \"asks\"",
        );
        let d = folder(
            "link",
            &[("tehas-plugin.json", &with_skill), ("real", "# grill")],
        );
        fs::create_dir_all(d.join("skills/grill")).unwrap();
        symlink(d.join("real"), d.join("skills/grill/GRILL.md")).unwrap();
        let r = check(&d).unwrap();
        assert!(
            r.refusals().iter().any(|w| w.contains("a link")),
            "{:?}",
            r.refusals()
        );
    }

    #[test]
    fn a_folder_with_a_gitattributes_file_at_any_depth_is_refused() {
        let files = [("tehas-plugin.json", manifest(r#""product""#))];
        for (case, at) in [("top", ".gitattributes"), ("deep", "src/a/.gitattributes")] {
            let mut all: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
            all.push((at, "Dockerfile export-subst\n"));
            let d = folder(&format!("attributes-{case}"), &all);
            assert_eq!(
                check(&d).unwrap().refusals(),
                [format!(
                    "{at}: a .gitattributes file, which would change the files the build is given"
                )]
            );
        }
        let all: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let d = folder("attributes-git", &all);
        fs::create_dir_all(d.join(".git/info")).unwrap();
        fs::write(d.join(".git/.gitattributes"), "x").unwrap();
        assert!(check(&d).unwrap().refusals().is_empty());
    }

    const MAIN: &str = "import { fs } from \"tehas\";\nexport function run(c) { fs.write(\"/out/a\", fs.read(\"/feed/host.json\")); }\n";

    fn driven(asks: &str) -> String {
        manifest(asks).replace(
            "\"asks\"",
            "\"timeout\": 60, \"driver\": \"dist/driver/main.js\", \"asks\"",
        )
    }

    /// The folder's dist/ is vetted, and its hash is the answer's.
    #[test]
    fn a_folder_s_dist_is_vetted_and_hashed() {
        let d = folder(
            "dist-ok",
            &[
                ("tehas-plugin.json", &driven(r#""feed:host""#)),
                ("dist/driver/main.js", MAIN),
                ("src/main.ts", "not vetted: only dist/ runs"),
            ],
        );
        let c = check(&d).unwrap();
        assert!(c.refusals().is_empty(), "{:?}", c.refusals());
        let want = tehas_core::plugin::dist::sha256(&[(
            "dist/driver/main.js".to_string(),
            MAIN.as_bytes().to_vec(),
        )]);
        let j: serde_json::Value = serde_json::from_str(&c.json().unwrap()).unwrap();
        assert_eq!(j["dist_sha256"], want);
        let text = c.text();
        assert!(
            text.iter().any(|l| *l == format!("  dist/: sha256 {want}")),
            "{text:?}"
        );
        for left in tehas_core::plugin::dist::LEFT {
            assert!(
                text.iter()
                    .any(|l| *l == format!("not checked here: {left}")),
                "{text:?}"
            );
        }

        // The asks must cover the calls, and a link in dist/ is no file.
        let d = folder(
            "dist-refused",
            &[
                ("tehas-plugin.json", &driven("")),
                (
                    "dist/driver/main.js",
                    "import { git } from \"tehas\";\nexport function run() { git.head(); }\n",
                ),
                ("real.js", "1;"),
            ],
        );
        symlink(d.join("real.js"), d.join("dist/driver/linked.js")).unwrap();
        assert_eq!(
            check(&d).unwrap().refusals(),
            [
                "dist/driver/linked.js: a link, which a commit's file is not",
                "dist/driver/main.js: uses git.head, which needs product or history",
            ]
        );
    }

    #[test]
    fn a_path_out_of_the_folder_is_never_read() {
        let d = folder("out", &[]);
        assert!(file_of(&d, "../etc/passwd", 10).is_err());
        assert!(file_of(&d, "/etc/passwd", 10).is_err());
        assert_eq!(file_of(&d, "missing.md", 10), Ok(None));
        fs::write(d.join("big"), "0123456789x").unwrap();
        assert_eq!(file_of(&d, "big", 10).unwrap_err(), "big is over 10 bytes");
    }
}
