//! A plugin's commit fetched and read
//! (docs/specs/2026-11-21-plugins-security.md, "The build" and "Granting"):
//! the commit into `~/tehas/plugins/<name>/repo.git`, and the manifest, the
//! skill files and `dist/` read from it and held to their rules. `review`
//! reads; `update` keeps what it came to in `state.json`.

use super::exec::{Cmd, Exec, Git};
use super::versions::Settled;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::file::{write_atomic, Temp};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::fetch::{self, MANIFEST};
use tehas_core::plugin::manifest::{self, Manifest};
use tehas_core::plugin::state::{State, Word};
use tehas_core::plugin::{compare, dist, hosts, requires, skill, version_pin, Grants, Pin};

pub(super) use tehas_core::sum::sha256_hex as sha256;

/// `~/tehas/plugins`.
pub fn root(home: &Path) -> PathBuf {
    home.join("plugins")
}

/// The directory of one plugin.
pub fn dir(home: &Path, name: &str) -> PathBuf {
    root(home).join(name)
}

fn repo(home: &Path, name: &str) -> String {
    dir(home, name).join("repo.git").display().to_string()
}

const STATE: &str = "state.json";

/// What `state.json` of a plugin holds. None: no file, or none this writes.
pub fn read_state(home: &Path, name: &str) -> Option<State> {
    let text = fs::read_to_string(dir(home, name).join(STATE)).ok()?;
    State::read(&text)
}

/// `state.json` written whole, by rename.
pub fn write_state(home: &Path, name: &str, s: &State) -> std::io::Result<()> {
    let d = dir(home, name);
    fs::create_dir_all(&d)?;
    let text = format!("{}\n", s.json());
    write_atomic(&d.join(STATE), text.as_bytes(), 0o644, &Temp::Unique)
}

const ENABLEMENT: &str = "enablement.json";

/// What `enablement.json` of a plugin holds. None: no file, or none this
/// writes. The gate holds a plugin it cannot read, so a dropped file is not
/// taken for served.
pub fn read_enablement(home: &Path, name: &str) -> Option<Enablement> {
    let text = fs::read_to_string(dir(home, name).join(ENABLEMENT)).ok()?;
    Enablement::read(&text)
}

/// `enablement.json` written whole, by rename.
pub fn write_enablement(home: &Path, name: &str, e: &Enablement) -> std::io::Result<()> {
    let d = dir(home, name);
    fs::create_dir_all(&d)?;
    let text = format!("{}\n", e.json());
    write_atomic(&d.join(ENABLEMENT), text.as_bytes(), 0o644, &Temp::Unique)
}

fn git_local(repo: &str, args: &[&str]) -> Cmd {
    let args = [&fetch::CACHE[..], args].concat();
    Cmd::git(Git::Local, fetch::git(repo, &args))
}

/// The ref that keeps `commit` through the clean-up.
fn keep(x: &mut dyn Exec, repo: &str, commit: &str) -> Result<(), String> {
    let kept = x.run(&git_local(
        repo,
        &["update-ref", &fetch::keep_ref(commit), commit],
    ));
    if !kept.ok {
        let why = super::quoted(&kept.err);
        return Err(format!("the commit {commit} could not be kept: {why}"));
    }
    Ok(())
}

/// An empty repository at `repo`.
pub fn init(x: &mut dyn Exec, repo: &str) -> Result<(), String> {
    fs::create_dir_all(repo).map_err(|e| format!("cannot make {repo}: {e}"))?;
    let args = ["init", "--quiet", "--bare", repo].map(str::to_string);
    let init = x.run(&Cmd::git(Git::Local, args.to_vec()));
    if !init.ok {
        return Err(format!("git init of {repo} failed: {}", init.err));
    }
    Ok(())
}

/// The commit in `repo.git`, fetched when it is not there yet. Err: why not.
pub fn fetched(x: &mut dyn Exec, home: &Path, pin: &Pin, commit: &str) -> Result<(), String> {
    let repo = repo(home, &pin.name);
    let has = |x: &mut dyn Exec| {
        x.run(&git_local(
            &repo,
            &["cat-file", "-e", &format!("{commit}^{{commit}}")],
        ))
        .ok
    };
    if !Path::new(&repo).join("HEAD").is_file() {
        init(x, &repo)?;
    } else if has(x) {
        // A take that was cut off can have left it without its ref, and the
        // clean-up drops what no ref names. One that has it needs no write.
        let named = x.run(&git_local(
            &repo,
            &["rev-parse", "--verify", "--quiet", &fetch::keep_ref(commit)],
        ));
        if named.ok && named.text() == commit {
            return Ok(());
        }
        return keep(x, &repo, commit);
    }
    // `timeout` runs git, so the command is given git's environment.
    let f = x.run(&Cmd {
        git: Git::Fetch,
        asks: Some(pin.url.clone()),
        ..Cmd::new("timeout", fetch::fetch(&repo, &pin.url, commit))
    });
    if !f.ok {
        let why = f.why.unwrap_or_else(|| super::quoted(&f.err));
        return Err(format!("the fetch of {commit} failed: {why}"));
    }
    if !has(x) {
        return Err(format!("the fetch did not bring the commit {commit}"));
    }
    Ok(())
}

/// A file of the commit, at most `max` bytes. Ok(None): no such file. Err:
/// one larger, or a read that failed.
fn blob(
    x: &mut dyn Exec,
    repo: &str,
    commit: &str,
    path: &str,
    max: u64,
) -> Result<Option<Vec<u8>>, String> {
    let at = super::quoted(path);
    // The entry's mode, not `cat-file -t`, which calls a link a blob too.
    let listed = x.run(&git_local(
        repo,
        &["--literal-pathspecs", "ls-tree", "-z", commit, "--", path],
    ));
    if !listed.ok {
        return Err(format!(
            "{at} could not be listed: {}",
            super::quoted(&listed.err)
        ));
    }
    let entry = listed.out.split(|b| *b == 0).find_map(|e| {
        let (meta, at) = std::str::from_utf8(e).ok()?.split_once('\t')?;
        (at == path).then(|| meta.split(' ').next().unwrap_or("").to_string())
    });
    match entry.as_deref() {
        None => return Ok(None),
        Some("100644" | "100755") => {}
        Some(_) => return Err(format!("{at} is not a regular file")),
    }
    let spec = format!("{commit}:{path}");
    let size = x.run(&git_local(repo, &["cat-file", "-s", &spec]));
    let n: u64 = size
        .text()
        .parse()
        .map_err(|_| format!("the size of {at} could not be read"))?;
    if n > max {
        return Err(format!("{at} is over {max} bytes"));
    }
    let got = x.run(&git_local(repo, &["cat-file", "blob", &spec]));
    if !got.ok {
        return Err(format!(
            "{at} could not be read: {}",
            super::quoted(&got.err)
        ));
    }
    Ok(Some(got.out))
}

/// A skill's file of the fetched commit, read as [`read`] reads it and held
/// to the skill's rules: its frontmatter's about and chats, and its text.
pub fn skill_file(
    x: &mut dyn Exec,
    home: &Path,
    name: &str,
    commit: &str,
    path: &str,
) -> Result<skill::File, String> {
    let bytes = blob(x, &repo(home, name), commit, path, skill::BYTES_MAX as u64)?
        .ok_or_else(|| format!("{}: not in the commit", super::quoted(path)))?;
    skill::read(&bytes, path).map_err(|why| format!("{}: {why}", super::quoted(path)))
}

/// A commit's manifest as read.
#[derive(Debug, Default)]
pub struct Reading {
    pub manifest: Option<Manifest>,
    /// The manifest as JSON, for what changed since another commit.
    pub raw: Value,
    pub sha256: String,
    /// The hash of `dist/` (plugin spec 2.0.0, part 3), with a manifest
    /// that could be read.
    pub dist_sha256: Option<String>,
    /// The files of `dist/` that vetting read, by their path in the
    /// repository: what the operator's vetting is held to.
    pub dist_files: Vec<(String, Vec<u8>)>,
    /// Each rule the commit breaks.
    pub refusals: Vec<String>,
    /// What is said of a commit that is not refused, each a line to show: a
    /// skill with no name or that no chat shows, and a skill's chat that 2.1
    /// drops. The last is deprecated for removal in v3.0, when such a name
    /// is a refusal.
    pub notes: Vec<String>,
}

impl Reading {
    /// Whether the manifest read now is not the one `kept` records.
    pub fn manifest_sha256_differs(&self, kept: Option<&str>) -> bool {
        kept != Some(self.sha256.as_str())
    }
}

/// The manifest, its skills and its `dist/`, read from the
/// fetched commit. Err: the manifest could not be read at all.
pub fn read(x: &mut dyn Exec, home: &Path, name: &str, commit: &str) -> Result<Reading, String> {
    let repo = repo(home, name);
    let listed = x.run(&git_local(
        &repo,
        &["ls-tree", "-r", "-z", "--name-only", commit],
    ));
    let paths: Vec<String> = if listed.ok {
        listed
            .out
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf8_lossy(p).into_owned())
            .collect()
    } else {
        Vec::new()
    };
    let mut file = |path: &str, max: u64| blob(x, &repo, commit, path, max);
    let mut r = reading(
        &mut file,
        name,
        &format!("the commit {commit}"),
        "the commit",
    )?;
    if listed.ok {
        r.refusals.extend(attributes_refusals(&paths));
        vet_dist(&mut r, &mut file, &paths);
        // The standard ships dist/ in the release package alone (#4206).
        let built = paths.iter().any(|p| p.starts_with(dist::DIST));
        if !built && r.refusals.iter().any(|w| w.ends_with(", not in dist/")) {
            r.refusals.push(format!(
                "the commit has no dist/, which is no fault of the plugin: {NO_PACKAGE}"
            ));
        }
    } else {
        r.refusals.push(format!(
            "the commit's files could not be listed: {}",
            listed.err
        ));
    }
    Ok(r)
}

/// Vet the files of `dist/` among `paths`, each read through `file` up to
/// its area's cap (the gate's one component at the door's component cap),
/// against the manifest `r` read (plugin spec 2.0.0,
/// part 3): their refusals join `r`'s, and their hash is kept. A file that
/// cannot be read, a link or one over its cap among them, is refused.
pub fn vet_dist<S: AsRef<str>>(r: &mut Reading, file: &mut File, paths: &[S]) {
    let Some(m) = &r.manifest else { return };
    let mut got = Vec::new();
    for p in paths.iter().map(AsRef::as_ref) {
        if !p.starts_with(dist::DIST) {
            continue;
        }
        match file(p, dist::read_max_of(m, p)) {
            Ok(Some(bytes)) => got.push((p.to_string(), bytes)),
            Ok(None) => {}
            Err(why) => r.refusals.push(why),
        }
    }
    let v = dist::vet(m, &got, hosts::shipped());
    r.refusals.extend(v.refusals);
    r.dist_sha256 = Some(v.sha256);
    r.dist_files = got;
}

/// `git archive` applies the commit's own `.gitattributes` (export-subst,
/// export-ignore, eol), so the files given would not be the files checked.
/// A plugin holds none.
pub fn attributes_refusals<S: AsRef<str>>(paths: &[S]) -> Vec<String> {
    paths
        .iter()
        .map(AsRef::as_ref)
        .filter(|p| p.rsplit('/').next() == Some(ATTRIBUTES))
        .map(|p| {
            format!(
                "{}: a {ATTRIBUTES} file, which would change the files the build is given",
                super::quoted(p)
            )
        })
        .collect()
}

const ATTRIBUTES: &str = ".gitattributes";

pub const NO_PACKAGE: &str = "this tehas does not read release packages yet (tehas-app/tehas-factory#4206), and the plugin standard keeps built code out of a commit";

/// A file of a plugin by its path, at most `max` bytes: Ok(None) when it is
/// not there, Err when it is there and cannot be read or is too large.
pub type File<'a> = dyn FnMut(&str, u64) -> Result<Option<Vec<u8>>, String> + 'a;

/// The manifest and its skills, read through `file`, from a
/// fetched commit or a folder: `whole` names it where the manifest is
/// missing, `place` where another file is. Err: no manifest.
pub fn reading(file: &mut File, name: &str, whole: &str, place: &str) -> Result<Reading, String> {
    let bytes = file(MANIFEST, manifest::BYTES_MAX as u64)?
        .ok_or_else(|| format!("{whole} has no {MANIFEST}"))?;
    let mut r = Reading {
        dist_files: Vec::new(),
        raw: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        sha256: sha256(&bytes),
        ..Reading::default()
    };
    let m = match manifest::read(&bytes, name) {
        Ok(m) => m,
        Err(why) => {
            r.refusals = why
                .into_iter()
                .map(|w| format!("{MANIFEST}: {w}"))
                .collect();
            return Ok(r);
        }
    };
    for path in &m.skills {
        let said = match file(path, skill::BYTES_MAX as u64) {
            Ok(Some(b)) => match skill::read(&b, path) {
                Ok(f) => {
                    let of = |n| format!("skill {}: {n}", super::quoted(path));
                    r.notes.extend(f.notes().into_iter().map(of));
                    None
                }
                Err(why) => Some(why),
            },
            Ok(None) => Some(format!("not in {place}")),
            Err(why) => Some(why),
        };
        if let Some(why) = said {
            r.refusals
                .push(format!("skill {}: {why}", super::quoted(path)));
        }
    }
    r.manifest = Some(m);
    Ok(r)
}

/// The pin fetched, read and held to its grants, as `tehas update` does it:
/// what it came to, also written to `state.json`. The update takes
/// [`prepare_view`]; this is the tests' way in.
#[cfg(test)]
pub fn prepare(x: &mut dyn Exec, home: &Path, pin: &Pin, grants: Option<&Grants>) -> State {
    prepare_view(x, home, pin, grants, None).state
}

/// What the dashboard may show of a ready plugin: its label, v1's view's
/// label when the manifest has `view`, and the views of `views`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub label: String,
    pub panel: Option<String>,
    pub views: Vec<tehas_core::plugin::manifest::View>,
}

/// What an update made of a plugin.
pub struct Prepared {
    pub state: State,
    /// What the dashboard may show of it, when it is ready.
    pub view: Option<Shown>,
    /// What a person is told of its version's tag, refused or not.
    pub says: Vec<String>,
}

/// The pin fetched, read and held to its grants and, of a version, to what
/// its tag and its manifest say.
pub fn prepare_view(
    x: &mut dyn Exec,
    home: &Path,
    pin: &Pin,
    grants: Option<&Grants>,
    version: Option<&Settled>,
) -> Prepared {
    let mut view = None;
    let mut says = Vec::new();
    let state = prepared(x, home, pin, grants, version, &mut view, &mut says);
    if let Err(e) = write_state(home, &pin.name, &state) {
        let why = format!("state.json could not be written: {e}");
        return Prepared {
            state: State::refused(&pin.commit, why),
            view: None,
            says,
        };
    }
    let view = view.filter(|_| state.state == Word::Ready);
    Prepared { state, view, says }
}

fn prepared(
    x: &mut dyn Exec,
    home: &Path,
    pin: &Pin,
    grants: Option<&Grants>,
    version: Option<&Settled>,
    view: &mut Option<Shown>,
    says: &mut Vec<String>,
) -> State {
    let c = &pin.commit;
    // Before the fetch: nothing of a version its tag refuses is brought.
    match version.map(|v| &v.tag) {
        Some(Err(why)) => return State::refused(c, why.clone()),
        Some(Ok(note)) => says.extend(note.clone()),
        None => {}
    }
    if let Err(why) = fetched(x, home, pin, c) {
        return State::refused(c, why);
    }
    let r = match read(x, home, &pin.name, c) {
        Ok(r) => r,
        Err(why) => return State::refused(c, why),
    };
    let mut refusals = r.refusals.clone();
    let Some(m) = &r.manifest else {
        return refused(c, &r, refusals);
    };
    refusals.extend(tehas_unmet(home, m));
    if let Some(v) = version {
        let named = m.version.as_ref().map(ToString::to_string);
        match version_pin::fits((&pin.name, &pin.url, &v.version), c, named.as_deref()) {
            Ok(note) => says.extend(note),
            Err(why) => refusals.push(why),
        }
    }
    let compared = compare(&m.asks, grants, c);
    if !compared.granted() {
        refusals.extend(compared.refusals());
    }
    if !refusals.is_empty() {
        // The dispatcher asks a refused plugin's start hook too, and holds.
        if !manifest::cycle_started_hooks(m).is_empty() {
            refusals.push(format!(
                "its start hook holds each cycle start while TEHAS_PLUGINS names it: tehas plugin disable {} lets them go",
                pin.name
            ));
        }
        return refused(c, &r, refusals);
    }
    let mut s = State::new(Word::Ready, c);
    *view = Some(Shown {
        label: m.label.clone(),
        panel: m.v1.view.clone(),
        views: m.views.clone(),
    });
    s.manifest_sha256 = Some(r.sha256.clone());
    s.waits = waits(m);
    s.idle = s.waits.is_some() && m.skills.is_empty();
    s
}

/// The parts of a plugin that only a run makes work: no tehas of this line
/// runs one yet. Its skills need none.
fn waits(m: &Manifest) -> Option<String> {
    let driver = m.driver.is_some().then_some("driver");
    let views = (!m.views.is_empty() || m.v1.view.is_some()).then_some("views");
    let hooks = (!m.hooks.is_empty()).then_some("hooks");
    let parts: Vec<&str> = [driver, views, hooks].into_iter().flatten().collect();
    let (last, before) = parts.split_last()?;
    Some(match before {
        [] => last.to_string(),
        _ => format!("{} and {last}", before.join(", ")),
    })
}

/// What does not work of the plugin `name`, as it is kept.
pub fn waiting(home: &Path, name: &str) -> String {
    read_state(home, name).map_or(String::new(), |s| s.waiting())
}

/// #4145: what the manifest requires of tehas, held to the release this
/// home runs, as `docs/version.txt` names it. Fails closed: no release
/// named leaves a plugin that requires tehas off.
pub fn tehas_unmet(home: &Path, m: &Manifest) -> Option<String> {
    let text = fs::read_to_string(home.join("docs/version.txt")).unwrap_or_default();
    requires::tehas_unmet(&m.requires, requires::line_of(&text))
}

fn refused(commit: &str, r: &Reading, why: Vec<String>) -> State {
    let mut s = State::refused(commit, why.join("; "));
    s.manifest_sha256 = (!r.sha256.is_empty()).then(|| r.sha256.clone());
    s
}

/// The refs of `repo.git` but the pin's taken out, so what a review fetched
/// goes, then `git gc`, and what a killed `tehas plugin take` left. Nothing
/// to do when there is no repository yet.
pub fn prune(x: &mut dyn Exec, home: &Path, pin: &Pin) -> Result<(), String> {
    super::take::clear(home, &pin.name)
        .map_err(|e| format!("what a take left could not be removed: {e}"))?;
    let repo = repo(home, &pin.name);
    if !Path::new(&repo).join("HEAD").is_file() {
        return Ok(());
    }
    let listed = x.run(&git_local(
        &repo,
        &["for-each-ref", "--format=%(refname)", "refs/tehas/"],
    ));
    if !listed.ok {
        return Err(format!("the refs could not be listed: {}", listed.err));
    }
    let keep = fetch::keep_ref(&pin.commit);
    for r in listed.text().lines().filter(|r| *r != keep) {
        let d = x.run(&git_local(&repo, &["update-ref", "-d", r]));
        if !d.ok {
            return Err(format!("{r} could not be removed: {}", d.err));
        }
    }
    let gc = x.run(&git_local(&repo, &["gc", "--prune=now", "--quiet"]));
    if !gc.ok {
        return Err(format!("git gc failed: {}", gc.err));
    }
    Ok(())
}

/// A plugin no longer in the settings: its directory.
/// Err: what could not be removed.
pub fn remove(home: &Path, name: &str) -> Result<(), String> {
    let d = dir(home, name);
    match fs::symlink_metadata(&d) {
        Ok(m) if m.is_dir() => {
            fs::remove_dir_all(&d).map_err(|e| format!("cannot remove {}: {e}", d.display()))
        }
        Ok(_) => fs::remove_file(&d).map_err(|e| format!("cannot remove {}: {e}", d.display())),
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::exec::fake::{fails, ok, Fake};
    use super::*;
    use tehas_core::testdir::TestDir;

    pub const C: &str = "0123456789abcdef0123456789abcdef01234567";
    pub const URL: &str = "https://github.com/tehas-app/tehas-plugin-floorplan";

    pub fn pin(commit: &str) -> Pin {
        Pin {
            name: "floorplan".into(),
            url: URL.into(),
            commit: commit.into(),
        }
    }

    /// A 2.2 manifest the reader reads.
    pub fn manifest(asks: &str) -> String {
        format!(
            r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan", "asks": [{asks}]}}"#
        )
    }

    /// A skill file as a 2.2 plugin writes one: its frontmatter, then text.
    pub const GRILL: &str = "---\ndescription: Grill\nchats: [obeya]\n---\n### Grill\n";

    pub fn skills_manifest() -> String {
        r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
           "asks": ["skill:grill"], "skills": ["skills/grill/SKILL.md"]}"#
            .to_string()
    }

    /// A home whose repo.git is there, so the init is not run, and git
    /// answering as for a good commit: `files` are the commit's.
    pub fn good(name: &str, files: &[(&str, &str)]) -> (TestDir, Fake) {
        let home = TestDir::new(name);
        let repo = dir(&home, "floorplan").join("repo.git");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let mut x = Fake::new();
        x.on("cat-file -e", ok(""));
        x.on("update-ref refs/tehas/", ok(""));
        x.on("ls-tree", ok(""));
        commit_files(&mut x, C, files);
        (home, x)
    }

    /// git answering for `files` as the regular files of `commit`, and for
    /// the listing of its tree as those files.
    pub fn commit_files(x: &mut Fake, commit: &str, files: &[(&str, &str)]) {
        for (path, text) in files {
            x.on(
                &format!("ls-tree -z {commit} -- {path}"),
                ok(&format!("100644 blob {}\t{path}\0", "e".repeat(40))),
            );
            x.on(
                &format!("cat-file -s {commit}:{path}"),
                ok(&format!("{}\n", text.len())),
            );
            x.on(&format!("cat-file blob {commit}:{path}"), ok(text));
        }
        let names: String = files.iter().map(|(p, _)| format!("{p}\0")).collect();
        x.on(&format!("ls-tree -r -z --name-only {commit}"), ok(&names));
    }

    /// What this tehas does not run is named beside the state, and kept for
    /// the list.
    #[test]
    fn a_plugin_whose_code_does_not_run_is_not_told_as_ready_alone() {
        let driver = "\"driver\": \"dist/driver/main.js\", \"timeout\": 60, \"asks\"";
        let with = |m: &str| m.replace("\"asks\"", driver);
        let (bare, skills) = (manifest(""), skills_manifest());
        for (m, skill, starts) in [
            (&bare, false, "ready"),
            (&with(&bare), false, "on, but not working: "),
            (&skills, true, "ready"),
            (&with(&skills), true, "ready, except its driver: "),
        ] {
            let mut files = vec![("tehas-plugin.json", m.as_str())];
            if m.contains("driver") {
                files.push((
                    "dist/driver/main.js",
                    "export function run(c) { return c; }\n",
                ));
            }
            let mut grants = C.to_string();
            if skill {
                files.push(("skills/grill/SKILL.md", GRILL));
                grants.push_str(" skill:grill");
            }
            let grants = tehas_core::plugin::grants(&grants).unwrap();
            let (home, mut x) = good("plugin-waits", &files);
            let s = prepare(&mut x, &home, &pin(C), Some(&grants));
            assert_eq!(s.state, Word::Ready, "{s:?}");
            assert!(s.told().starts_with(starts), "{}", s.told());
            assert_eq!(starts == "ready", s.told() == "ready");
            assert_eq!(read_state(&home, "floorplan").unwrap().told(), s.told());
        }
    }

    /// A start hook cannot be granted, so its plugin is refused; one that the
    /// settings name all the same holds every start, and the refusal says it.
    #[test]
    fn a_refused_plugin_with_a_start_hook_is_told_to_hold_the_starts() {
        for (at, starts) in [
            ("hook:before:cycle.started", true),
            ("hook:after:change.offered", false),
        ] {
            let hooks =
                format!(r#""hooks": [{{"at": "{at}", "entry": "dist/hook/a.js"}}], "asks""#);
            let m = manifest(&format!("\"{at}\"")).replace("\"asks\"", &hooks);
            let files = [
                ("tehas-plugin.json", &*m),
                ("dist/hook/a.js", "export {};\n"),
            ];
            let (home, mut x) = good("plugin-hook", &files);
            let none = tehas_core::plugin::grants(C).unwrap();
            let s = prepare(&mut x, &home, &pin(C), Some(&none));
            assert_eq!(s.state, Word::Refused, "{s:?}");
            let why = s.refusal.unwrap();
            assert_eq!(
                why.contains("its start hook holds each cycle start"),
                starts,
                "{why}"
            );
            if !starts {
                let all = tehas_core::plugin::grants(&format!("{C} {at}")).unwrap();
                let s = prepare(&mut x, &home, &pin(C), Some(&all));
                assert!(
                    s.told().starts_with("on, but not working: "),
                    "{}",
                    s.told()
                );
            }
        }
    }

    fn granted(words: &str) -> Grants {
        tehas_core::plugin::grants(&format!("{C} {words}")).unwrap()
    }

    /// The one module a gate hook runs as a component is read up to the
    /// door's component cap, not a core module's: the file seam is
    /// asked at the larger bound for the hook entry's listed path, and
    /// the dist is kept. A core module beside it is still read at a
    /// module's bound and kept by its own cap.
    #[test]
    fn the_gate_component_of_a_dist_is_read_up_to_the_door_s_cap() {
        let m = manifest::read(
            r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
                "asks": ["product", "hook:before:cycle.started"], "timeout": 60,
                "driver": "dist/driver/main.js",
                "hooks": [{"at": "hook:before:cycle.started",
                            "entry": "dist/wasm/gate.wasm"}],
                "wasm": {"gate": {"path": "dist/wasm/gate.wasm"},
                          "score": {"path": "dist/wasm/score.wasm"}}}"#
                .as_bytes(),
            "floorplan",
        )
        .unwrap();
        let mut r = Reading {
            manifest: Some(m),
            ..Reading::default()
        };
        let gate_len = (8usize << 20) + 1;
        let mut bounds: Vec<(String, u64)> = Vec::new();
        let mut file = |path: &str, max: u64| -> Result<Option<Vec<u8>>, String> {
            bounds.push((path.to_string(), max));
            let bytes: Vec<u8> = match path {
                "dist/driver/main.js" => b"export function run(c) { return c; }\n".to_vec(),
                "dist/wasm/gate.wasm" => vec![0u8; gate_len],
                "dist/wasm/score.wasm" => vec![0u8; 64],
                _ => return Ok(None),
            };
            if bytes.len() as u64 > max {
                return Err(format!("{path}: over {max} bytes"));
            }
            Ok(Some(bytes))
        };
        vet_dist(
            &mut r,
            &mut file,
            &[
                "dist/driver/main.js",
                "dist/wasm/gate.wasm",
                "dist/wasm/score.wasm",
            ],
        );
        assert!(r.refusals.is_empty(), "{:?}", r.refusals);
        assert_eq!(
            r.dist_files.len(),
            3,
            "the gate's component rides with the rest"
        );
        let bound = |p: &str| {
            bounds
                .iter()
                .find(|(b, _)| b == p)
                .map(|(_, m)| *m)
                .unwrap_or_else(|| panic!("{p} was never read"))
        };
        assert!(
            bound("dist/wasm/gate.wasm") > (8 << 20),
            "the gate's component is read past a module's bound: {}",
            bound("dist/wasm/gate.wasm")
        );
        assert_eq!(
            bound("dist/wasm/score.wasm"),
            8 << 20,
            "a core module keeps its own"
        );
    }

    #[test]
    fn a_good_pin_is_fetched_read_and_ready() {
        let m = manifest(r#""product""#);
        let (home, mut x) = good("plugin-good", &[("tehas-plugin.json", &m)]);
        x.times("cat-file -e", fails("missing"), 1);
        x.on("fetch --quiet", ok(""));
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        assert_eq!(s.manifest_sha256, Some(sha256(m.as_bytes())));
        assert_eq!(read_state(&home, "floorplan"), Some(s));
        assert!(x.ran_any("fetch --quiet"));
    }

    #[test]
    fn a_commit_the_fetch_did_not_bring_is_refused() {
        let (home, mut x) = good("plugin-nofetch", &[]);
        x.on("cat-file -e", fails("missing"));
        x.on("fetch --quiet", ok(""));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(s.state, Word::Refused);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the fetch did not bring the commit {C}").as_str())
        );
        x.on("fetch --quiet", fails("fatal: unable to access"));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the fetch of {C} failed: \"fatal: unable to access\"").as_str())
        );
        let fetch = x.ran.iter().find(|l| l.contains("fetch --quiet")).unwrap();
        assert!(fetch.starts_with("timeout 600 git -C "), "{fetch}");
        assert!(fetch.contains(
            "-c protocol.allow=never -c protocol.https.allow=always -c http.followRedirects=false"
        ));
        assert!(fetch.ends_with(&format!("{URL} +{C}:refs/tehas/{C}")));
    }

    #[test]
    fn a_first_fetch_makes_the_bare_repository() {
        let home = TestDir::new("plugin-init");
        let mut x = Fake::new();
        x.on("init --quiet --bare", ok(""));
        x.on("fetch", fails("offline"));
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(s.state, Word::Refused);
        assert!(
            x.ran[0].starts_with("git init --quiet --bare "),
            "{:?}",
            x.ran
        );
        assert!(x.ran[0].ends_with("/plugins/floorplan/repo.git"));
        assert!(!x.ran_any("cat-file -e"), "{:?}", x.ran);
    }

    #[test]
    fn a_missing_manifest_is_a_read_that_failed() {
        let (home, mut x) = good("plugin-nomanifest", &[]);
        let s = prepare(&mut x, &home, &pin(C), None);
        assert_eq!(
            s.refusal.as_deref(),
            Some(format!("the commit {C} has no tehas-plugin.json").as_str())
        );
    }

    #[test]
    fn a_manifest_that_breaks_a_rule_refuses_and_runs_nothing() {
        let m = manifest(r#""product", "weather""#);
        let (home, mut x) = good("plugin-rules", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.state, Word::Refused);
        assert!(
            s.refusal
                .as_deref()
                .is_some_and(|w| w.contains("weather: is not a grant 2.0 knows")),
            "{:?}",
            s.refusal
        );
        let (home, mut x) = good(
            "plugin-rules-2",
            &[("tehas-plugin.json", r#"{"plugin": 2}"#)],
        );
        let s = prepare(&mut x, &home, &pin(C), None);
        assert!(s.refusal.unwrap().starts_with("tehas-plugin.json: "));
    }

    #[test]
    fn a_plugin_that_requires_a_tehas_this_is_not_is_left_off_with_why() {
        let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
            "requires": {"tehas": "2.1", "industry": "9.9"}, "asks": ["product"]}"#;
        let at = |case: &str, version: Option<&str>| {
            let (home, mut x) = good(case, &[("tehas-plugin.json", m)]);
            if let Some(v) = version {
                fs::create_dir_all(home.join("docs")).unwrap();
                fs::write(home.join("docs/version.txt"), v).unwrap();
            }
            prepare(&mut x, &home, &pin(C), Some(&granted("product")))
        };
        let s = at("plugin-requires-none", None);
        assert_eq!(s.state, Word::Refused);
        assert_eq!(
            s.refusal.as_deref(),
            Some("it requires tehas 2.1, and this tehas names no release in docs/version.txt")
        );
        let s = at("plugin-requires-old", Some("v2.0.1+abc1234\n"));
        assert_eq!(
            s.refusal.as_deref(),
            Some("it requires tehas 2.1, and this tehas is 2.0")
        );
        // Industry's need is industry's to check, so only tehas's is held.
        let s = at("plugin-requires-met", Some("v2.1.0-beta.1+abc1234\n"));
        assert_eq!(s.state, Word::Ready, "{:?}", s.refusal);
    }

    // git archive would expand `$Format:%B$` into the commit's message.
    #[test]
    fn a_commit_with_a_gitattributes_file_at_any_depth_is_refused() {
        let m = manifest(r#""product""#);
        for (case, at) in [("top", ".gitattributes"), ("deep", "src/a/.gitattributes")] {
            let (home, mut x) = good(
                &format!("plugin-attributes-{case}"),
                &[
                    ("tehas-plugin.json", &m),
                    (at, "dist/driver/main.js export-subst\n"),
                ],
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
            assert_eq!(s.state, Word::Refused);
            assert_eq!(
                s.refusal,
                Some(format!(
                    "\"{at}\": a .gitattributes file, which would change the files the build is given"
                ))
            );
            assert!(!x.ran_any("archive"));
        }
        let (home, mut x) = good("plugin-attributes-unlisted", &[("tehas-plugin.json", &m)]);
        x.on("ls-tree -r", fails("fatal: bad tree"));
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("the commit's files could not be listed: fatal: bad tree")
        );
        assert_eq!(
            attributes_refusals(&["x.gitattributes", ".gitattributes.d/a", "a/b"]),
            Vec::<String>::new()
        );
    }

    // `cat-file -t` calls a link a blob: its text is the link's target, so
    // the mode of the entry is what is checked before any text is read.
    #[test]
    fn a_skill_file_that_is_not_a_regular_file_is_refused() {
        let m = skills_manifest();
        for mode in ["120000", "160000", "040000"] {
            let (home, mut x) = good(
                &format!("plugin-link-{mode}"),
                &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
            );
            x.on(
                &format!("ls-tree -z {C} -- skills/grill/SKILL.md"),
                ok(&format!(
                    "{mode} blob {}\tskills/grill/SKILL.md\0",
                    "e".repeat(40)
                )),
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
            assert_eq!(
                s.refusal.as_deref(),
                Some("skill \"skills/grill/SKILL.md\": \"skills/grill/SKILL.md\" is not a regular file"),
                "{mode}"
            );
            assert!(
                !x.ran_any(&format!("cat-file blob {C}:skills/grill/SKILL.md")),
                "{mode}"
            );
        }
        let (home, mut x) = good(
            "plugin-exec",
            &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
        );
        x.on(
            &format!("ls-tree -z {C} -- skills/grill/SKILL.md"),
            ok(&format!(
                "100755 blob {}\tskills/grill/SKILL.md\0",
                "e".repeat(40)
            )),
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        let f = skill_file(&mut x, &home, "floorplan", C, "skills/grill/SKILL.md").unwrap();
        assert_eq!(
            (f.about.as_str(), f.text.as_str()),
            ("Grill", "### Grill\n")
        );
    }

    #[test]
    fn an_ask_not_granted_refuses_the_plugin() {
        let m = manifest(r#""product", "view""#);
        let (home, mut x) = good("plugin-ungranted", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("product")));
        assert_eq!(s.refusal.as_deref(), Some("view is asked and not granted"));
        let other =
            tehas_core::plugin::grants(&format!("{} product view", "f".repeat(40))).unwrap();
        let s = prepare(&mut x, &home, &pin(C), Some(&other));
        assert_eq!(
            s.refusal.as_deref(),
            Some("the grants are for another commit; product is asked and not granted; view is asked and not granted")
        );
    }

    /// A skills-only plugin reads its skill files and is ready; a file that
    /// breaks the skill rules, or is missing, refuses.
    #[test]
    fn a_plugin_of_skills_only_is_ready() {
        let m = skills_manifest();
        let (home, mut x) = good(
            "plugin-skills",
            &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", GRILL)],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        let (home, mut x) = good(
            "plugin-skills-bad",
            &[
                ("tehas-plugin.json", &m),
                (
                    "skills/grill/SKILL.md",
                    "---\ndescription: Grill\nchats: [obeya]\n---\n<!-- hidden -->\n",
                ),
            ],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("skill \"skills/grill/SKILL.md\": a < before a letter, /, ! or ? may read as HTML: write it as &lt;, and a placeholder in braces, such as {name}")
        );
        // #3371's fallback: a skill with no chats is ready and shows in no
        // chat; ops/src/plugin/skills.rs holds the listing's test.
        let (home, mut x) = good(
            "plugin-skills-nochats",
            &[
                ("tehas-plugin.json", &m),
                (
                    "skills/grill/SKILL.md",
                    "---\ndescription: Grill\n---\n### Grill\n",
                ),
            ],
        );
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(s.state, Word::Ready, "{s:?}");
        assert_eq!(s.refusal, None);
        // A skill's about is its frontmatter's: a file without one, or
        // with a chat the host has not, refuses, naming the field.
        for (name, text, why) in [
            (
                "plugin-skills-bare",
                "### Grill\n",
                "frontmatter is missing: the file opens with a --- line",
            ),
            (
                "plugin-skills-chat",
                "---\ndescription: Grill\nchats: [Slack]\n---\n### Grill\n",
                "frontmatter.chats: \"Slack\" is not a chat: one of assistant, plugin or an annex name",
            ),
        ] {
            let (home, mut x) = good(
                name,
                &[("tehas-plugin.json", &m), ("skills/grill/SKILL.md", text)],
            );
            let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
            let want = format!("skill \"skills/grill/SKILL.md\": {why}");
            assert_eq!(s.refusal.as_deref(), Some(want.as_str()), "{name}");
        }
        let (home, mut x) = good("plugin-skills-gone", &[("tehas-plugin.json", &m)]);
        let s = prepare(&mut x, &home, &pin(C), Some(&granted("skill:grill")));
        assert_eq!(
            s.refusal.as_deref(),
            Some("skill \"skills/grill/SKILL.md\": not in the commit")
        );
    }

    #[test]
    fn the_refs_but_the_pins_are_pruned_then_the_repository_collected() {
        let (home, mut x) = good("plugin-prune", &[]);
        let other = "f".repeat(40);
        x.on(
            "for-each-ref",
            ok(&format!("refs/tehas/{C}\nrefs/tehas/{other}\n")),
        );
        x.on("update-ref -d", ok(""));
        x.on("gc --prune=now --quiet", ok(""));
        prune(&mut x, &home, &pin(C)).unwrap();
        assert!(x.ran_any(&format!("update-ref -d refs/tehas/{other}")));
        assert!(!x.ran_any(&format!("update-ref -d refs/tehas/{C}")));
        let gc = x.ran.last().unwrap();
        assert!(
            gc.starts_with("git -C ") && gc.ends_with(" gc --prune=now --quiet"),
            "{gc}"
        );
        let fresh = TestDir::new("plugin-prune-none");
        let mut y = Fake::new();
        prune(&mut y, &fresh, &pin(C)).unwrap();
        assert!(y.ran.is_empty());
    }

    #[test]
    fn a_plugin_taken_out_loses_its_directory() {
        let (home, _) = good("plugin-remove", &[]);
        remove(&home, "floorplan").unwrap();
        assert!(!dir(&home, "floorplan").exists());
    }

    /// What a commit gives, a path of its tree and the fetch's words, shows
    /// quoted, escaped and cut in a refusal.
    #[test]
    fn what_a_commit_gives_is_shown_cut() {
        let long = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let mut got: Vec<String> = attributes_refusals(&[format!("{long}/.gitattributes")])
            .iter()
            .filter_map(|w| super::super::unruly(w))
            .collect();
        let (home, mut x) = good("plugin-long-fetch", &[]);
        x.on("cat-file -e", fails("missing"));
        x.on("fetch --quiet", fails(&long));
        let s = prepare(&mut x, &home, &pin(C), None);
        got.extend(super::super::unruly(s.refusal.as_deref().unwrap_or("")));
        let dist = format!("dist/driver/{long}.js");
        let m = manifest("");
        let (home, mut x) = good(
            "plugin-long-dist",
            &[("tehas-plugin.json", &m), (&dist, "1;\n")],
        );
        x.on(
            &format!("ls-tree -z {C} -- {dist}"),
            ok(&format!("120000 blob {}\t{dist}\0", "e".repeat(40))),
        );
        let s = prepare(&mut x, &home, &pin(C), None);
        got.extend(super::super::unruly(s.refusal.as_deref().unwrap_or("")));
        assert!(got.is_empty(), "{got:#?}");
    }
}
