//! `cargo xtask adapter-vet --package <tgz> [--write] [--base <ref>]
//! [--root <dir>]`: the vetting tool of the neutral adapter host
//! (tehas-app/tehas-factory#5177).
//!
//! The vetted entry of the adapter is not typed by a person: this tool
//! recomputes every field of it from the released asset and the pin, and
//! a field it cannot derive is a failure, not a literal. The asset is
//! read in memory, checked to the pin's `asset-sha256` before any of it
//! is taken out, and never unpacked over the tree. It then runs the
//! reach's own laws, the host's own table load, the law that no exact
//! row may lie idle, and the corpus laws over every document, with the
//! words the entry's `reach.answers` gives.
//!
//! Without `--write` it compares every derived field with the entry of
//! `api/plugins-default`: an entry that is not the asset's own is
//! refused. With `--write` it writes the pin and the entry, keeping the
//! fields the list itself owns. One grant may stand in the entry without
//! the asset's word, `cycle-lend`, as [`lend`] bounds it: the run says so
//! on a line of its own, and `--write` keeps it or refuses. Either way it
//! then compares entry, table and method rows with the `--base` ref
//! (default `HEAD`) and prints every difference whole, documents with
//! their text: the differences the closed list covers end the run in
//! `same`, and every other difference ends it in `wider`, for an ask of
//! its own with a security read. What it prints was written by the
//! plugin: control, bidirectional and invisible characters are escaped,
//! and every such line gets a prefix, so none reads as the last line or
//! as a command of the workflow.
//!
//! Exit: 0 the entry is the asset's own (the last line says `same` or
//! `wider`); 2 an entry the asset does not give, a reach refused, a
//! table refused, a row no route uses, a document that breaks a corpus
//! law or an exception that is no longer needed; 64 usage; 78 a pin, a
//! package, a list or a base it cannot read.

pub mod asset;
pub mod derive;
pub mod diff;
pub mod laws;
mod lend;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use tehas_core::features::AdapterPin;
use tehas_core::outln;
use tehas_core::plugin::vetted::{parse_defaults, DefaultEntry, Entry};

/// The pin, under the root.
const PIN: &str = "api/adapter/component.pin";

/// The default entries, under the root.
const DEFAULTS: &str = "api/plugins-default";

/// What one run was asked to do.
pub struct Options {
    /// The released package to vet.
    pub package: PathBuf,
    /// Write the pin and the entry from the asset.
    pub write: bool,
    /// The ref to compare with, `HEAD` when none is given.
    pub base: String,
    /// The checkout root.
    pub root: PathBuf,
}

/// The outside world of one run, read through two handles so the laws
/// can run over a fixture: `read_ref` answers a file of a git ref,
/// `fetch` answers the released package of a tag. The command of the
/// gate gives the real ones; a test gives its own.
/// One file of one git ref, or none when git cannot answer.
type RefReader<'a> = dyn Fn(&str, &str) -> Option<Vec<u8>> + 'a;

/// The released package of one tag, or none when it cannot be had.
type Fetcher<'a> = dyn Fn(&str) -> Option<Vec<u8>> + 'a;

pub struct Effects<'a> {
    pub read_ref: Box<RefReader<'a>>,
    pub fetch: Box<Fetcher<'a>>,
}

/// The finished run: what the reader should see, and the verdict the
/// pass ends on.
pub struct Report {
    /// What the tool did not judge and tells its reader, printed first:
    /// no difference and no verdict, plugin text escaped.
    pub notes: Vec<String>,
    /// Every line of the verdict, in order, plugin text escaped.
    pub lines: Vec<String>,
    /// The tool's own last line.
    pub last: &'static str,
}

pub fn run(args: &[String]) -> ExitCode {
    let Some(opts) = parse(args) else {
        eprintln!("xtask: usage: xtask adapter-vet --package <tgz> [--write] [--base <ref>] [--root <dir>]");
        return ExitCode::from(64);
    };
    let effects = Effects {
        read_ref: Box::new(git_show),
        fetch: Box::new(fetch_release),
    };
    match vet(&opts, &effects) {
        Ok(report) => {
            for line in report.notes.iter().chain(&report.lines) {
                outln!("{line}");
            }
            outln!("{}", report.last);
            ExitCode::SUCCESS
        }
        Err((code, refusals)) => {
            for why in &refusals {
                eprintln!("adapter-vet: {why}");
            }
            ExitCode::from(code)
        }
    }
}

/// Parse the arguments of one run.
fn parse(args: &[String]) -> Option<Options> {
    let mut opts = Options {
        package: PathBuf::new(),
        write: false,
        base: "HEAD".to_string(),
        root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
    };
    let mut i = 0;
    let mut package = None;
    while i < args.len() {
        match args[i].as_str() {
            "--write" => opts.write = true,
            "--package" | "--base" | "--root" if i + 1 < args.len() => {
                let value = args[i + 1].clone();
                match args[i].as_str() {
                    "--package" => package = Some(PathBuf::from(value)),
                    "--base" => opts.base = value,
                    "--root" => opts.root = PathBuf::from(value),
                    _ => unreachable!("matched above"),
                }
                i += 2;
                continue;
            }
            _ => return None,
        }
        i += 1;
    }
    opts.package = package?;
    Some(opts)
}

/// One vetting. `Err((code, refusals))` says what refused the entry, the
/// reach, the table, a row or a document; `Ok` says the entry is the
/// asset's own and names the verdict.
pub fn vet(opts: &Options, effects: &Effects<'_>) -> Result<Report, (u8, Vec<String>)> {
    let pin = read_pin(&opts.root)?;
    let package =
        asset::read(&opts.package, &pin.asset).map_err(|(code, why)| (code, vec![why]))?;
    let mut derived = derive::entry(&package, &pin).map_err(|why| (2, why))?;
    if let Some(why) = lend::outlived(&derived.entry, &pin.tag) {
        return Err((2, vec![why]));
    }
    let refusals = laws::check(&derived);
    if !refusals.is_empty() {
        return Err((2, refusals));
    }
    let current = read_current(&opts.root)?;
    let base_bytes = (effects.read_ref)(&opts.base, DEFAULTS).ok_or_else(|| {
        (
            78,
            vec![format!("{} at {} cannot be read", DEFAULTS, opts.base)],
        )
    })?;
    let mut notes = laws::unmeasured(&derived);
    notes.extend(laws::answers_otherwise(&derived));
    let mut said = Vec::new();
    match lend::held(&current.entry, &derived.entry) {
        lend::Held::AsLent(with)
            if opts.write || derive::differences(&current.entry, &with).is_empty() =>
        {
            derived.entry = *with;
            let refusals = laws::check(&derived);
            if !refusals.is_empty() {
                return Err((2, refusals));
            }
            said.push(lend::used(&pin.tag));
        }
        lend::Held::Otherwise if opts.write => return Err((2, vec![lend::unkept()])),
        _ => {}
    }
    if opts.write {
        let mut report = write(
            opts,
            effects,
            &pin,
            &package,
            derived,
            &current,
            &base_bytes,
        )?;
        said.append(&mut report.lines);
        report.lines = said;
        report.notes = notes;
        return Ok(report);
    }
    let mut lines = Vec::new();
    for (name, was, now) in derive::differences(&current.entry, &derived.entry) {
        lines.push(format!("entry not the asset's own: {name}"));
        lines.extend(quoted(&format!("was {was}")));
        lines.extend(quoted(&format!("now {now}")));
    }
    if !lines.is_empty() {
        return Err((2, lines));
    }
    let verdicts = compare(effects, &pin, &opts.base, &derived, &base_bytes);
    said.extend(report_lines(&verdicts));
    Ok(Report {
        notes,
        lines: said,
        last: verdicts.last_line(),
    })
}

/// The differences the closed list judged, as printed lines: the
/// tool's own words first, the whole difference beneath them on
/// prefixed lines.
fn report_lines(verdicts: &diff::Verdict) -> Vec<String> {
    let mut lines = Vec::new();
    for d in &verdicts.lines {
        lines.push(format!("{}: {}", d.verdict, d.what));
        lines.extend(d.whole.iter().cloned());
    }
    lines
}

/// Compare the derived entry, table and method rows with the base: the
/// pass ends in `same` when every difference lies on the closed list,
/// and in `wider` when any does not.
fn compare(
    effects: &Effects<'_>,
    pin: &AdapterPin,
    base: &str,
    derived: &derive::Derived,
    base_bytes: &[u8],
) -> diff::Verdict {
    let mut lines: Vec<diff::Difference> = Vec::new();
    let base_defaults = parse_defaults(base_bytes);
    let base_entry = base_defaults.as_ref().ok().and_then(|d| {
        d.entries
            .iter()
            .find(|e| e.plugin == derive::PLUGIN)
            .cloned()
    });
    match base_entry {
        None => {
            // The base list reads the ref but the tool cannot read the
            // entry, or the entry is gone: a list with a field the
            // reader does not know is wider, whatever the field means,
            // for the tool cannot say what it holds.
            let why = match base_defaults {
                Err(why) => format!(
                    "the base entry is one this tool does not read: {}",
                    escaped(&why)
                ),
                Ok(_) => format!("the base names no entry of {}", escaped(derive::PLUGIN)),
            };
            lines.push(diff::Difference {
                verdict: "wider",
                what: why,
                whole: Vec::new(),
            });
            return diff::verdict(lines);
        }
        Some(entry) => {
            lines.extend(diff::entry_differences(&entry.entry, &derived.entry));
            // Documents with their text: where the operations the entry
            // names are not the asset's, the reader sees the text the
            // asset carries.
            if let Some(d) = lines.iter_mut().find(|d| d.what == "entry.operations") {
                d.whole.extend(documents_whole(derived));
            }
            let same_routes = entry
                .entry
                .routes_sha256
                .as_deref()
                .is_some_and(|h| h == derived.entry.routes_sha256.as_deref().unwrap_or(""));
            if !same_routes {
                lines.extend(compare_table(effects, pin, base, &entry.entry, derived));
            }
        }
    }
    diff::verdict(lines)
}

/// Each document the asset carries, named and quoted, for a report of
/// changed documents.
fn documents_whole(derived: &derive::Derived) -> Vec<String> {
    let Some(bytes) = &derived.operations else {
        return Vec::new();
    };
    let Ok(read) = tehas_core::plugin::dist::operations::read(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for op in &read.operations {
        out.push(format!(
            "document {} {}",
            escaped(&op.name),
            escaped(&op.sha256)
        ));
        out.extend(quoted(&op.text));
    }
    out
}

/// Read the base release's package, through the pin the base names, and
/// compare table and method rows inside it. A base the tool cannot read
/// is wider whole.
fn compare_table(
    effects: &Effects<'_>,
    pin: &AdapterPin,
    base: &str,
    base_entry: &Entry,
    derived: &derive::Derived,
) -> Vec<diff::Difference> {
    let base_pin = (effects.read_ref)(base, PIN)
        .and_then(|b| AdapterPin::parse(&String::from_utf8_lossy(&b)).ok());
    let bytes = match &base_pin {
        Some(p) if p.tag == pin.tag && p.asset == pin.asset => {
            // The base pins the very package before us: its table is the
            // one we hold, and only the entry differed.
            return Vec::new();
        }
        Some(p) => (effects.fetch)(&p.tag),
        None => None,
    };
    let Some(bytes) = bytes else {
        return vec![wider("the base package cannot be read")];
    };
    let base_asset = match asset::from_bytes(&bytes, &base_pin.map(|p| p.asset).unwrap_or_default())
    {
        Ok(a) => a,
        Err(_) => return vec![wider("the base package is not its pin's own")],
    };
    let (Some(routes), ops) = (
        base_asset.get(asset::ROUTES).map(<[u8]>::to_vec),
        base_asset.get(asset::OPERATIONS).map(<[u8]>::to_vec),
    ) else {
        return vec![wider("the base package carries no table")];
    };
    let base_adapter =
        tehas_core::plugin::dist::read_adapter(&routes, ops.as_deref(), base_entry.reach.as_ref());
    match base_adapter {
        Ok(a) => diff::table_differences(&a, base_entry.reach.as_ref(), derived),
        Err(why) => vec![diff::Difference {
            verdict: "wider",
            what: format!("the base table does not read: {}", escaped(&why)),
            whole: Vec::new(),
        }],
    }
}

fn wider(what: &str) -> diff::Difference {
    diff::Difference {
        verdict: "wider",
        what: what.to_string(),
        whole: Vec::new(),
    }
}

/// Write the pin and the entry from the asset, keeping the fields the
/// list itself owns.
fn write(
    opts: &Options,
    effects: &Effects<'_>,
    pin: &AdapterPin,
    package: &asset::Asset,
    mut derived: derive::Derived,
    current: &DefaultEntry,
    base_bytes: &[u8],
) -> Result<Report, (u8, Vec<String>)> {
    derive::keep_list_state(&mut derived.entry, &current.entry);
    let mut defaults = parse_defaults(
        &std::fs::read(opts.root.join(DEFAULTS))
            .map_err(|e| (78, vec![format!("{DEFAULTS}: {e}")]))?,
    )
    .map_err(|why| (78, vec![why]))?;
    for e in &mut defaults.entries {
        if e.plugin == derive::PLUGIN {
            e.entry = derived.entry.clone();
        }
    }
    let text = serde_json::to_string_pretty(&defaults)
        .map_err(|e| (1, vec![format!("the entries do not write: {e}")]))?;
    std::fs::write(opts.root.join(DEFAULTS), format!("{text}\n"))
        .map_err(|e| (1, vec![format!("{DEFAULTS}: {e}")]))?;
    let pin_text = format!(
        "tag={}\ncommit={}\nasset-sha256={}\ncomponent-sha256={}\n",
        pin.tag,
        pin.commit,
        tehas_core::sum::sha256_hex(&package.bytes),
        derived
            .entry
            .wasm
            .get("dist/wasm/adapter.wasm")
            .map(|w| w.sha256.clone())
            .unwrap_or_default(),
    );
    std::fs::write(opts.root.join(PIN), pin_text).map_err(|e| (1, vec![format!("{PIN}: {e}")]))?;
    let verdicts = compare(effects, pin, &opts.base, &derived, base_bytes);
    Ok(Report {
        notes: Vec::new(),
        lines: report_lines(&verdicts),
        last: verdicts.last_line(),
    })
}

/// The pin of the checkout, read whole and parsed by its one owner.
fn read_pin(root: &Path) -> Result<AdapterPin, (u8, Vec<String>)> {
    let path = root.join(PIN);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| (78, vec![format!("{} cannot be read: {e}", path.display())]))?;
    AdapterPin::parse(&text).map_err(|why| (78, vec![format!("{}: {why}", path.display())]))
}

/// The adapter's entry of the checkout's `api/plugins-default`.
fn read_current(root: &Path) -> Result<DefaultEntry, (u8, Vec<String>)> {
    let path = root.join(DEFAULTS);
    let bytes = std::fs::read(&path)
        .map_err(|e| (78, vec![format!("{} cannot be read: {e}", path.display())]))?;
    let defaults = parse_defaults(&bytes).map_err(|why| (2, vec![format!("{DEFAULTS}: {why}")]))?;
    defaults
        .entries
        .into_iter()
        .find(|e| e.plugin == derive::PLUGIN)
        .ok_or_else(|| {
            (
                2,
                vec![format!("{DEFAULTS} names no entry of {}", derive::PLUGIN)],
            )
        })
}

/// `git show <ref>:<path>`: one file of one ref, or none when git cannot
/// answer.
fn git_show(reference: &str, path: &str) -> Option<Vec<u8>> {
    let out = std::process::Command::new("git")
        .arg("show")
        .arg(format!("{reference}:{path}"))
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(out.stdout)
}

/// The released package of one tag, by the same public transfer the
/// fetch reads. No credential rides it.
fn fetch_release(tag: &str) -> Option<Vec<u8>> {
    let asset = tehas_ops::update::entry::package_of(derive::PLUGIN, tag.trim_start_matches('v')).1;
    let url = format!(
        "https://github.com/{}/releases/download/{tag}/{asset}",
        derive::PLUGIN_REPO
    );
    let dir = std::env::temp_dir().join(format!("tehas-adapter-vet-fetch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok()?;
    let status = std::process::Command::new("curl")
        .arg("-fsSL")
        .arg("--retry")
        .arg("5")
        .arg("--retry-all-errors")
        .arg("--retry-delay")
        .arg("5")
        .arg("-o")
        .arg(dir.join(&asset))
        .arg(&url)
        .stdout(std::process::Stdio::null())
        .status()
        .ok()?;
    let bytes = std::fs::read(dir.join(&asset)).ok();
    let _ = std::fs::remove_dir_all(&dir);
    if !status.success() {
        return None;
    }
    bytes
}

/// The whole difference of one field: both sides, escaped and prefixed,
/// so none of the plugin's words reads as the tool's own.
pub fn differ_whole(was: &str, now: &str) -> Vec<String> {
    if was == now {
        return Vec::new();
    }
    let mut out = quoted(&format!("was {was}"));
    out.extend(quoted(&format!("now {now}")));
    out
}

/// Escape text a plugin wrote for one line the tool prints: control,
/// bidirectional and invisible characters are escaped, so none can steer
/// the reader or hide what a difference says.
pub fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            // Bidirectional and zero-width characters: none may steer
            // the reader of a printed difference.
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {
                out.push_str(&format!("\\u{{{:x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Plugin-authored text for the report: escaped, on prefixed lines, so
/// none of it reads as the tool's own or as a command of the workflow.
pub fn quoted(text: &str) -> Vec<String> {
    escaped(text)
        .split('\n')
        .map(|line| format!("> {line}"))
        .collect()
}

#[cfg(test)]
mod tests;
