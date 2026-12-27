//! The host's models.json. A provider may name a second endpoint that serves
//! the same models, and the token for each:
//!
//!   "baseUrl": "https://llm.example/v1",          "apiKey": "$TEHAS_MODEL_KEY_MAIN",
//!   "backupBaseUrl": "https://fleet.example/v1",  "backupApiKey": "$TEHAS_MODEL_KEY_FLEET"
//!
//! An apiKey is a word without "$" or "!" (such as "unused"), or
//! "$TEHAS_MODEL_KEY_<NAME>": a variable set in ~/.config/tehas/env, never in
//! the instance directory, which is in a repository. backupApiKey defaults to
//! apiKey. Pi reads the same "$NAME" form from its environment.
//!
//! Only the backup is new to Pi. A container is given a models.json of its own
//! with every provider on the endpoint picked at its start, and without the
//! backup keys. A cycle stays on its endpoint: one that fails mid-cycle is
//! retried by Pi, not switched.
//!
//! install.sh asks for the check of the keys with the rest of its findings
//! (`console update findings`), from the console it builds first.

use crate::jq::J;
use crate::kept;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// The models the agents use: (provider, model), the subagent's first, each pair once.
pub fn used() -> Vec<(String, String)> {
    used_from(|k| std::env::var(k).unwrap_or_default())
}

/// [`used`] from the variables `env` gives, for a caller that loaded them itself.
pub fn used_from(env: impl Fn(&str) -> String) -> Vec<(String, String)> {
    let mut used: Vec<(String, String)> = Vec::new();
    let mut pairs = vec![(
        env("PI_ENSEMBLE_SUBAGENT_PROVIDER"),
        env("PI_ENSEMBLE_SUBAGENT_MODEL"),
    )];
    for r in crate::settings::rules::ROLES {
        let m = env(&format!("PI_ENSEMBLE_MODEL_{r}"));
        if !m.is_empty() {
            pairs.push((env(&format!("PI_ENSEMBLE_PROVIDER_{r}")), m));
        }
    }
    for p in pairs {
        if !p.0.is_empty() && !p.1.is_empty() && !used.contains(&p) {
            used.push(p);
        }
    }
    used
}

/// curl with these arguments and the text on its standard input, as a caller
/// runs it: what it printed, or how it failed.
pub type Curl<'a> = &'a dyn Fn(&[String], &str) -> Result<String, NoAnswer>;

/// How a curl failed.
#[derive(Debug)]
pub enum NoAnswer {
    /// It could not be started.
    NotRun,
    /// Its exit status, None when it was killed, and what it said on stderr.
    Failed(Option<i32>, String),
}

/// Ok when the endpoint answers and offers every model, else the words the
/// hold says.
pub fn ask(url: &str, key: &str, models: &[String], curl: Curl) -> Result<(), String> {
    let args = ["-fsS", "-K", "-", "-m", "10", &format!("{url}/models")].map(String::from);
    let out = curl(&args, &auth(key)).map_err(|e| why(&e))?;
    let list: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
    let Some(data) = list
        .get("data")
        .and_then(Value::as_array)
        .filter(|d| !d.is_empty())
    else {
        return Err("offers no models".into());
    };
    for m in models {
        if !data
            .iter()
            .any(|x| x.get("id").and_then(Value::as_str) == Some(m))
        {
            return Err(format!("does not offer {m}"));
        }
    }
    Ok(())
}

/// A run of curl as [`Curl`] gives it, from its exit status (None when it was
/// killed or could not be started) and what it printed. A curl that could not
/// be started says so on stderr, as `call` words it.
pub fn answered(status: Option<i32>, out: String, err: String) -> Result<String, NoAnswer> {
    match status {
        Some(0) => Ok(out),
        None if err == "curl could not be run" => Err(NoAnswer::NotRun),
        _ => Err(NoAnswer::Failed(status, err)),
    }
}

/// The hold's words for a failed ask: a curl that could not be started, an
/// HTTP error (curl's exit 22 under -f) with its code, or no answer in time
/// or at all. Only the code is taken from curl's words.
fn why(e: &NoAnswer) -> String {
    match e {
        NoAnswer::NotRun => "could not be asked: curl could not be run".into(),
        NoAnswer::Failed(Some(22), err) => {
            let code: String = err
                .split_once("returned error: ")
                .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
                .unwrap_or_default();
            match code.len() {
                3 => format!("refused the request with HTTP {code}"),
                _ => "refused the request".into(),
            }
        }
        NoAnswer::Failed(..) => "does not answer".into(),
    }
}

/// "main" when it offers the provider's models, else
/// "backup" when that does, else "main". No call without a backupBaseUrl.
pub fn pick(
    file: &ModelFile,
    provider: &str,
    used: &[(String, String)],
    curl: Curl,
) -> &'static str {
    let backup = file.url(provider, "backup");
    if backup.is_empty() {
        return "main";
    }
    let models: Vec<String> = used
        .iter()
        .filter(|(p, _)| p == provider)
        .map(|(_, m)| m.clone())
        .collect();
    let main_ok = ask(
        &file.url(provider, "main"),
        &file.key(provider, "main"),
        &models,
        curl,
    );
    if main_ok.is_err() && ask(&backup, &file.key(provider, "backup"), &models, curl).is_ok() {
        "backup"
    } else {
        "main"
    }
}

pub struct ModelFile {
    /// The file, null when there is none or it cannot be read.
    pub json: Value,
}

/// The variables the file names, sorted, each once. Only a key
/// [`names_a_token`] accepts names one, the rule [`keys_ok`] refuses a file
/// by: a key it refuses, `$PATH` say, names no variable a container is given.
pub fn key_names(models: &Value) -> Vec<String> {
    let mut names: Vec<String> = keys(models)
        .filter(|(_, k)| names_a_token(k))
        .map(|(_, k)| variable(k).to_string())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Every key is a word or a set token. Why not is the message for standard
/// error.
pub fn keys_ok(models: &Value, file: &str, set: impl Fn(&str) -> bool) -> Result<(), String> {
    // `keys` reads only a map, so any other shape would pass unread.
    if models
        .get("providers")
        .is_some_and(|p| !p.is_object() && !p.is_null())
    {
        return Err(format!(
            "models.json: providers is not a map of provider names (see {file})"
        ));
    }
    if let Some((provider, _)) =
        keys(models).find(|(_, k)| !names_a_token(k) && k.contains(['$', '!']))
    {
        return Err(format!(
            "models.json: provider {provider} has an apiKey that is neither a word nor $TEHAS_MODEL_KEY_<NAME> (see {file})"
        ));
    }
    match key_names(models).into_iter().find(|name| !set(name)) {
        Some(name) => Err(format!(
            "models.json names {name} and it is not set: put it in ~/.config/tehas/env"
        )),
        None => Ok(()),
    }
}

// Every provider's two keys, as (provider, key).
fn keys(models: &Value) -> impl Iterator<Item = (&str, &str)> {
    models
        .get("providers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .flat_map(|(name, p)| {
            ["apiKey", "backupApiKey"]
                .into_iter()
                .filter_map(move |k| Some((name.as_str(), p.get(k)?.as_str()?)))
        })
}

// The name in `$NAME` or `${NAME}`, each brace alone too; a word as it is.
fn variable(key: &str) -> &str {
    let name = key.strip_prefix('$').unwrap_or(key);
    let name = name.strip_prefix('{').unwrap_or(name);
    name.strip_suffix('}').unwrap_or(name)
}

// `$TEHAS_MODEL_KEY_<NAME>` or `${TEHAS_MODEL_KEY_<NAME>}`, each brace alone
// too.
fn names_a_token(key: &str) -> bool {
    let Some(rest) = key.strip_prefix('$') else {
        return false;
    };
    let rest = rest.strip_prefix('{').unwrap_or(rest);
    let rest = rest.strip_suffix('}').unwrap_or(rest);
    rest.strip_prefix("TEHAS_MODEL_KEY_").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    })
}

// The tokens a header's text names: `$TEHAS_MODEL_KEY_<NAME>`, in braces or
// not, anywhere in it.
fn tokens_in(text: &str) -> impl Iterator<Item = &str> {
    text.split('$').skip(1).filter_map(|rest| {
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        let end = rest
            .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            .unwrap_or(rest.len());
        Some(&rest[..end]).filter(|name| name.starts_with("TEHAS_MODEL_KEY_"))
    })
}

/// The host's file, under HOME.
pub fn host_path() -> String {
    format!(
        "{}/.pi/agent/models.json",
        std::env::var("HOME").unwrap_or_default()
    )
}

/// [`keys_ok`] of the host's file, against the environment, and
/// [`in_force`] of it, against the instance's own models.json. A file that is
/// not there or cannot be read names no key.
pub fn host_keys_ok() -> Result<(), String> {
    let file = host_path();
    ModelFile::read(&file).may_be_used(&file)
}

/// What puts the instance's settings in use, for a person to paste: the
/// install.sh of the tree the host runs, as `tehas update` chooses the tree,
/// or on a factory that an industry runs the industry's own command, which
/// writes the instance's files again and installs them.
fn put_in_use(var: &dyn Fn(&str) -> String) -> String {
    if !(var("TEHAS_MANAGER_NAME").is_empty() && var("TEHAS_MANAGER_VERSION").is_empty()) {
        return "run on the industry's host, with this factory's name: sudo industry factory create <name>".into();
    }
    let home = match var("TEHAS_HOME") {
        home if home.is_empty() => Path::new(&var("HOME")).join("tehas"),
        home => home.into(),
    };
    let current = home.join("current");
    let of_a_release = match var("TEHAS_UPDATE_FROM") {
        from if from.is_empty() => current.is_symlink(),
        from => from == "release",
    };
    let tree = if of_a_release {
        current
    } else {
        home.join("platform")
    };
    let install = tree.join("install.sh");
    if !install.is_file() {
        return "run the install.sh of the release or the checkout this host was installed from"
            .into();
    }
    format!(
        "run: {}",
        crate::install::quoted(&install.display().to_string())
    )
}

/// Whether every endpoint `host` gives a token to is one that `own`, the
/// instance's file, gives the same token to. install.sh makes the first from
/// the second. Err is the provider they part on.
fn in_force(host: &ModelFile, own: &ModelFile) -> Result<(), String> {
    let named = own.tokens();
    match host
        .tokens()
        .into_iter()
        .find(|(_, url, name)| !named.iter().any(|(_, u, n)| u == url && n == name))
    {
        Some((provider, _, _)) => Err(provider),
        None => Ok(()),
    }
}

/// curl with these arguments and the text on its standard input.
pub fn curl(args: &[String], input: &str) -> Result<String, NoAnswer> {
    let Ok(mut child) = Command::new("curl")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    else {
        return Err(NoAnswer::NotRun);
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| NoAnswer::Failed(None, e.to_string()))?;
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    match out.status.code() {
        Some(0) => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        code => Err(NoAnswer::Failed(code, err)),
    }
}

fn set(obj: &mut J, key: &str, value: J) {
    if let J::Obj(fields) = obj {
        match fields.iter_mut().find(|(k, _)| k == key) {
            Some(field) => field.1 = value,
            None => fields.push((key.to_string(), value)),
        }
    }
}

// A provider without its backup keys. None for what can hold no keys.
fn strip(provider: &mut J) -> Option<()> {
    match provider {
        J::Obj(entry) => entry.retain(|(k, _)| k != "backupBaseUrl" && k != "backupApiKey"),
        J::Null => {}
        _ => return None,
    }
    Some(())
}

/// The file as a container is given it: each provider on its picked endpoint
/// and without the backup keys, and the providers moved to their backup, in
/// the file's order. Key order and number text stay as the file has them.
/// None for what no provider list can be read in.
pub fn resolved(text: &str, used: &[(String, String)], curl: Curl) -> Option<(J, Vec<String>)> {
    let mut doc = J::parse(text)?;
    if !matches!(doc, J::Obj(_) | J::Null) {
        return None;
    }
    let file = ModelFile {
        json: serde_json::from_str(text).ok()?,
    };
    let mut moved = Vec::new();
    let providers = match &mut doc {
        J::Obj(top) => top.iter_mut().find(|(k, _)| k == "providers"),
        _ => None,
    };
    match providers.map(|(_, list)| list) {
        Some(J::Obj(list)) => {
            for (name, p) in list {
                strip(p)?;
                if pick(&file, name, used, curl) != "backup" {
                    continue;
                }
                set(p, "baseUrl", J::str(file.url(name, "backup")));
                let key = file.key(name, "backup");
                if !key.is_empty() {
                    set(p, "apiKey", J::str(&key));
                }
                moved.push(name.clone());
            }
        }
        Some(J::Arr(list)) => {
            for p in list {
                strip(p)?;
            }
        }
        _ => {}
    }
    Some((doc, moved))
}

/// What [`write`] did.
pub struct Written {
    /// The variables the host's file names, for a container's environment.
    pub keys: Vec<String>,
    /// The providers on their backup.
    pub moved: Vec<String>,
}

/// Write a container's models.json to `out`, on the endpoints picked now. None
/// when the host's file cannot be used; a bad key says why on standard error.
pub fn write(out: &Path) -> Option<Written> {
    let file = host_path();
    let text = String::from_utf8_lossy(&fs::read(&file).ok()?).into_owned();
    let json = serde_json::from_str(&text).unwrap_or(Value::Null);
    if let Err(why) = (ModelFile { json }).may_be_used(&file) {
        eprintln!("tehas: {why}");
        return None;
    }
    let (done, moved) = resolved(&text, &used(), &curl)?;
    let new = out.with_extension("json.new");
    fs::write(&new, format!("{}\n", done.pretty())).ok()?;
    fs::rename(&new, out).ok()?;
    let keys = key_names(&serde_json::from_str(&text).ok()?);
    Some(Written { keys, moved })
}

/// [`write`] for a container with a state directory: <out>, and in `endpoints`
/// one line "<provider> backup" for each provider on its backup.
pub fn write_for_container(out: &Path, endpoints: &Path) -> Option<()> {
    let lines: String = write(out)?
        .moved
        .iter()
        .map(|name| format!("{name} backup\n"))
        .collect();
    fs::write(endpoints, lines).ok()
}

/// What a container that is given a model list and no variable has of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyOf {
    /// No key is in the file, and the provider asks for none.
    None,
    /// The provider's key is a variable or a command, which the container lacks.
    Needed,
    /// A key stands in the file in words, of any provider.
    Written,
    /// The file has no list of providers.
    Unread,
}

/// The fewest letters of a word that is taken for a key: "unused" is none.
const KEY_IN_WORDS: usize = 8;

impl ModelFile {
    /// What a container that is given this file and no variable has of a key, for
    /// `provider`, or for any of them when it is empty. A value at any depth
    /// counts, a model's header as well as the provider's own key.
    pub fn key_for(&self, provider: &str) -> KeyOf {
        let Some(providers) = self.json.get("providers").and_then(Value::as_object) else {
            return KeyOf::Unread;
        };
        let mut found = KeyOf::None;
        for (name, entry) in providers {
            let mut left = vec![("", entry)];
            while let Some((under, value)) = left.pop() {
                match value {
                    Value::Object(map) => left.extend(map.iter().map(|(k, v)| (k.as_str(), v))),
                    Value::Array(list) => left.extend(list.iter().map(|v| (under, v))),
                    Value::String(word) if word.starts_with('!') || word.contains('$') => {
                        if provider.is_empty() || provider == name {
                            found = KeyOf::Needed;
                        }
                    }
                    Value::String(word) if key_in_words(under, word) => return KeyOf::Written,
                    _ => {}
                }
            }
        }
        found
    }

    pub fn read(path: &str) -> ModelFile {
        let json = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        ModelFile { json }
    }

    /// [`host_keys_ok`] of this file, the installed one, read from `file`.
    fn may_be_used(&self, file: &str) -> Result<(), String> {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        keys_ok(&self.json, file, |name| !var(name).is_empty())?;
        if self.tokens().is_empty() {
            return Ok(());
        }
        let own = kept::MODELS.within(Path::new(&var("TEHAS_INSTANCE_DIR")));
        let shown = own.display();
        let unread = |why: String| {
            let then = put_in_use(&var);
            format!(
                "the model list of the settings cannot be read: {shown} {why}. Put it right, then {then}"
            )
        };
        let text = fs::read_to_string(&own).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => unread("is not there".into()),
            _ => unread(format!("gave: {e}")),
        })?;
        let json = serde_json::from_str(&text).map_err(|_| unread("is not valid JSON".into()))?;
        in_force(self, &ModelFile { json }).map_err(|provider| {
            let then = put_in_use(&var);
            format!(
                "{file} is not the model list of the settings: {shown} does not give provider {provider} that endpoint with that key. To put the settings in use, {then}"
            )
        })
    }

    /// Each endpoint that is given a token: its provider, its url and the
    /// variable that holds the token. As Pi 1.10 reads the file, a model's own
    /// `baseUrl` wins over its provider's and is given the provider's key, and
    /// a header may name a variable as a key does. A provider with no url has
    /// the one Pi knows by its name.
    fn tokens(&self) -> Vec<(String, String, String)> {
        let providers = self.json.get("providers").and_then(Value::as_object);
        let mut found = Vec::new();
        for (provider, entry) in providers.into_iter().flatten() {
            let models = || {
                let list = entry.get("models").and_then(Value::as_array);
                list.into_iter().flatten()
            };
            let overrides = entry.get("modelOverrides").and_then(Value::as_object);
            let in_headers: Vec<&str> = [entry]
                .into_iter()
                .chain(models())
                .chain(overrides.into_iter().flat_map(|o| o.values()))
                .filter_map(|e| e.get("headers")?.as_object())
                .flat_map(|headers| headers.values())
                .filter_map(Value::as_str)
                .flat_map(tokens_in)
                .collect();
            for end in ["main", "backup"] {
                let (url, key) = (self.url(provider, end), self.key(provider, end));
                if end == "backup" && url.is_empty() {
                    continue;
                }
                let of_models = models().filter_map(|m| m.get("baseUrl")?.as_str());
                for url in [url.as_str()].into_iter().chain(of_models) {
                    let key = names_a_token(&key).then(|| variable(&key));
                    for name in key.into_iter().chain(in_headers.iter().copied()) {
                        found.push((provider.clone(), url.to_string(), name.to_string()));
                    }
                }
            }
        }
        found
    }

    /// The url of a provider's main or backup endpoint, empty when it has none.
    pub fn url(&self, provider: &str, end: &str) -> String {
        let k = if end == "main" {
            "baseUrl"
        } else {
            "backupBaseUrl"
        };
        self.json
            .get("providers")
            .and_then(|x| x.get(provider))
            .and_then(|x| x.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    /// The key of an endpoint as the file writes it. A backup with none has
    /// the main endpoint's.
    pub fn key(&self, provider: &str, end: &str) -> String {
        let pr = self.json.get("providers").and_then(|x| x.get(provider));
        let k = |n: &str| pr.and_then(|x| x.get(n)).and_then(Value::as_str);
        let v = if end == "main" {
            k("apiKey")
        } else {
            k("backupApiKey").or_else(|| k("apiKey"))
        };
        v.unwrap_or("").to_string()
    }
}

/// Whether `word`, the value named `under`, is a key in words: the value of a
/// name that says so, a header that carries one, or a url with an account.
fn key_in_words(under: &str, word: &str) -> bool {
    let under = under.to_ascii_lowercase();
    if under.ends_with("url") {
        return word.contains('@');
    }
    let header = matches!(under.as_str(), "authorization" | "cookie") && !word.is_empty();
    header || (crate::secret::secret_name(&under) && word.chars().count() >= KEY_IN_WORDS)
}

/// curl's config line for a key named by a variable, empty for a plain word
/// or a variable that is not set. It goes to curl on standard input with
/// `-K -`, never on a command line.
pub fn auth(key: &str) -> String {
    auth_from(key, |name| std::env::var(name).unwrap_or_default())
}

/// [`auth`] with the variable's value taken from `value`: for a caller
/// that holds the environment itself, as [`used_from`] holds the
/// variables.
pub(crate) fn auth_from(key: &str, value: impl Fn(&str) -> String) -> String {
    let name = variable(key);
    if name == key {
        return String::new();
    }
    let v = value(name);
    // A line end would start a line of curl's config of its own.
    if v.is_empty() || v.chars().any(char::is_control) {
        String::new()
    } else {
        let v = v.replace('\\', "\\\\").replace('"', "\\\"");
        format!("header = \"Authorization: Bearer {v}\"\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(json: Value) -> ModelFile {
        ModelFile { json }
    }

    fn printed(out: &str) -> Result<String, NoAnswer> {
        Ok(out.into())
    }

    fn failed(status: Option<i32>, err: &str) -> Result<String, NoAnswer> {
        Err(NoAnswer::Failed(status, err.into()))
    }

    fn down() -> Result<String, NoAnswer> {
        failed(Some(7), "curl: (7) Failed to connect to u port 80")
    }

    #[test]
    fn a_key_that_a_container_could_read_or_lacks_is_seen() {
        let key = |providers: &str, of: &str| {
            let text = format!("{{\"providers\": {providers}}}");
            super::ModelFile {
                json: serde_json::from_str(&text).unwrap(),
            }
            .key_for(of)
        };
        let two = r#"{"keyed": {"apiKey": "$TEHAS_MODEL_KEY_MAIN"},
            "open": {"baseUrl": "http://m/v1", "apiKey": "unused", "models": [{"id": "m"}]}}"#;
        assert_eq!(key(two, "open"), KeyOf::None);
        assert_eq!(key(two, "keyed"), KeyOf::Needed);
        assert_eq!(key(two, ""), KeyOf::Needed);
        for (entry, want) in [
            (r#"{"apiKey": "!cat /a/key"}"#, KeyOf::Needed),
            (
                r#"{"headers": {"X-A": "k $TEHAS_MODEL_KEY_MAIN"}}"#,
                KeyOf::Needed,
            ),
            (r#"{"apiKey": "a-key-in-words"}"#, KeyOf::Written),
            (
                r#"{"models": [{"headers": {"Authorization": "x"}}]}"#,
                KeyOf::Written,
            ),
            (r#"{"baseUrl": "http://a:b@m/v1"}"#, KeyOf::Written),
        ] {
            assert_eq!(key(&format!("{{\"p\": {entry}}}"), "p"), want, "{entry}");
            // Another provider's key in words can be read as well.
            let beside = key(&format!("{{\"p\": {entry}, \"o\": {{}}}}"), "o");
            assert_eq!(beside == KeyOf::Written, want == KeyOf::Written, "{entry}");
        }
        let gone = ModelFile { json: Value::Null };
        assert_eq!(gone.key_for("p"), KeyOf::Unread);
    }

    #[test]
    fn an_endpoint_is_asked_for_every_model() {
        let offers = |out: &'static str| move |_: &[String], _: &str| printed(out);
        let m = ["a".to_string()];
        assert_eq!(
            ask("u", "w", &m, &|_, _| down()).unwrap_err(),
            "does not answer"
        );
        assert_eq!(
            ask("u", "w", &m, &offers("{}")).unwrap_err(),
            "offers no models"
        );
        assert_eq!(
            ask("u", "w", &m, &offers(r#"{"data":[{"id":"b"}]}"#)).unwrap_err(),
            "does not offer a"
        );
        assert!(ask("u", "w", &m, &offers(r#"{"data":[{"id":"a"}]}"#)).is_ok());
    }

    #[test]
    fn a_failed_ask_says_which_way_it_failed() {
        let m = ["a".to_string()];
        let said = |status: Option<i32>, err: &'static str| {
            ask("u", "w", &m, &move |_, _| failed(status, err)).unwrap_err()
        };
        let refused = "curl: (22) The requested URL returned error: 401\n";
        assert_eq!(said(Some(22), refused), "refused the request with HTTP 401");
        let busy = "curl: (22) The requested URL returned error: 429 Too Many Requests";
        assert_eq!(said(Some(22), busy), "refused the request with HTTP 429");
        assert_eq!(said(Some(22), ""), "refused the request");
        assert_eq!(
            ask("u", "w", &m, &|_, _| Err(NoAnswer::NotRun)).unwrap_err(),
            "could not be asked: curl could not be run"
        );
        // Killed at the bound, or out of time under -m.
        assert_eq!(said(None, ""), "does not answer");
        assert_eq!(said(Some(28), "curl: (28) timed out"), "does not answer");
        assert_eq!(
            said(Some(7), "curl: (7) Failed to connect"),
            "does not answer"
        );
    }

    #[test]
    fn a_run_of_curl_is_an_answer_or_how_it_failed() {
        let a = |status, err: &str| answered(status, "out".into(), err.into());
        assert_eq!(a(Some(0), "").unwrap(), "out");
        assert!(matches!(
            a(None, "curl could not be run"),
            Err(NoAnswer::NotRun)
        ));
        assert!(matches!(a(None, ""), Err(NoAnswer::Failed(None, _))));
        assert!(matches!(
            a(Some(22), "e"),
            Err(NoAnswer::Failed(Some(22), e)) if e == "e"
        ));
    }

    #[test]
    fn the_backup_is_picked_only_when_it_offers_what_the_main_does_not() {
        let f = of(serde_json::json!({"providers": {"p": {"baseUrl": "m", "backupBaseUrl": "b"}}}));
        let used = [
            ("p".to_string(), "a".to_string()),
            ("q".to_string(), "z".to_string()),
        ];
        let good = r#"{"data":[{"id":"a"}]}"#.to_string();
        let up = |host: &'static str| {
            let good = good.clone();
            move |args: &[String], _: &str| match args[5].starts_with(host) {
                true => printed(&good),
                false => down(),
            }
        };
        assert_eq!(pick(&f, "p", &used, &up("m/")), "main");
        assert_eq!(pick(&f, "p", &used, &up("b/")), "backup");
        assert_eq!(pick(&f, "p", &used, &up("x/")), "main");
        let none = of(serde_json::json!({"providers": {"p": {"baseUrl": "m"}}}));
        assert_eq!(pick(&none, "p", &used, &|_, _| panic!("asked")), "main");
    }
    use serde_json::json;

    fn file() -> ModelFile {
        ModelFile {
            json: json!({"providers": {
                "two": {"baseUrl": "https://main.example/v1", "apiKey": "$TEHAS_MODEL_KEY_MAIN",
                        "backupBaseUrl": "https://backup.example/v1", "backupApiKey": "$TEHAS_MODEL_KEY_FLEET"},
                "one": {"baseUrl": "https://only.example/v1", "apiKey": "unused"},
                "odd": {"baseUrl": 7}
            }}),
        }
    }

    #[test]
    fn a_provider_names_its_two_endpoints() {
        let f = file();
        assert_eq!(f.url("two", "main"), "https://main.example/v1");
        assert_eq!(f.url("two", "backup"), "https://backup.example/v1");
        assert_eq!(f.key("two", "main"), "$TEHAS_MODEL_KEY_MAIN");
        assert_eq!(f.key("two", "backup"), "$TEHAS_MODEL_KEY_FLEET");
    }

    #[test]
    fn a_backup_with_no_key_has_the_main_key() {
        assert_eq!(file().key("one", "backup"), "unused");
    }

    #[test]
    fn what_is_not_there_is_empty() {
        let f = file();
        assert_eq!(f.url("one", "backup"), "");
        assert_eq!(f.url("odd", "main"), "");
        assert_eq!(f.url("none", "main"), "");
        assert_eq!(f.key("none", "main"), "");
        let none = ModelFile::read("/nonexistent/models.json");
        assert!(none.json.is_null());
        assert_eq!(none.url("two", "main"), "");
    }

    const TWO: &str = r#"{"providers":{
      "main":{"baseUrl":"http://m/v1","apiKey":"$TEHAS_MODEL_KEY_MAIN","backupBaseUrl":"http://b/v1","backupApiKey":"${TEHAS_MODEL_KEY_FLEET}","models":[{"id":"big","cost":0.10}]},
      "word":{"baseUrl":"http://w/v1","apiKey":"unused"}},"z":1}"#;

    fn two_used() -> Vec<(String, String)> {
        vec![("main".to_string(), "big".to_string())]
    }

    // An endpoint that offers the model when its url starts `host`.
    fn only(host: &'static str) -> impl Fn(&[String], &str) -> Result<String, NoAnswer> {
        move |args, _| match args[5].starts_with(host) {
            true => printed(r#"{"data":[{"id":"big"}]}"#),
            false => down(),
        }
    }

    #[test]
    fn the_names_are_sorted_each_once_and_without_their_marks() {
        assert_eq!(
            key_names(&serde_json::from_str(TWO).unwrap()),
            ["TEHAS_MODEL_KEY_FLEET", "TEHAS_MODEL_KEY_MAIN"]
        );
        assert!(key_names(&json!({})).is_empty());
    }

    /// The names a container is given are read by the one rule that refuses
    /// a key at load: a value it refuses names no variable, and every name
    /// collected comes from a value it accepts.
    #[test]
    fn a_name_is_collected_only_from_a_key_the_strict_rule_accepts() {
        let spellings = [
            "$TEHAS_MODEL_KEY_MAIN",
            "${TEHAS_MODEL_KEY_MAIN}",
            "${TEHAS_MODEL_KEY_MAIN",
            "$TEHAS_MODEL_KEY_MAIN}",
            "TEHAS_MODEL_KEY_MAIN}",
            "$PATH",
            "${HOME}",
            "$GH_TOKEN",
            "$TEHAS_MODEL_KEY_",
            "$TEHAS_MODEL_KEY_lower",
            "$TEHAS_MODEL_KEY_A B",
            "${{TEHAS_MODEL_KEY_MAIN}}",
            "unused",
            "",
        ];
        for key in spellings {
            let file = json!({"providers": {"p": {"apiKey": key, "backupApiKey": key}}});
            let names = key_names(&file);
            if names_a_token(key) {
                assert_eq!(names, ["TEHAS_MODEL_KEY_MAIN"], "{key}");
            } else {
                assert!(names.is_empty(), "{key} gave {names:?}");
            }
        }
        // The four spellings of a token keep working.
        for key in [
            "$TEHAS_MODEL_KEY_MAIN",
            "${TEHAS_MODEL_KEY_MAIN}",
            "${TEHAS_MODEL_KEY_MAIN",
            "$TEHAS_MODEL_KEY_MAIN}",
        ] {
            assert!(names_a_token(key), "{key}");
        }
        assert_eq!(
            keys_ok(&json!({"providers": {"p": {"apiKey": "$PATH"}}}), "f", |_| true),
            Err("models.json: provider p has an apiKey that is neither a word nor $TEHAS_MODEL_KEY_<NAME> (see f)".to_string())
        );
    }

    #[test]
    fn a_key_is_a_word_or_a_set_token() {
        let two: Value = serde_json::from_str(TWO).unwrap();
        assert_eq!(keys_ok(&two, "f", |_| true), Ok(()));
        assert_eq!(
            keys_ok(&two, "f", |k| k != "TEHAS_MODEL_KEY_FLEET"),
            Err("models.json names TEHAS_MODEL_KEY_FLEET and it is not set: put it in ~/.config/tehas/env".to_string())
        );
        for bad in [
            "$OTHER",
            "pass!word",
            "a$b",
            "$TEHAS_MODEL_KEY_",
            "$TEHAS_MODEL_KEY_a",
        ] {
            assert_eq!(
                keys_ok(&json!({"providers": {"odd": {"apiKey": bad}}}), "f", |_| true),
                Err("models.json: provider odd has an apiKey that is neither a word nor $TEHAS_MODEL_KEY_<NAME> (see f)".to_string()),
                "{bad}"
            );
        }
    }

    #[test]
    fn providers_of_another_shape_are_refused_unread() {
        for providers in [
            json!([{"apiKey": "$GH_TOKEN"}]),
            json!([{"apiKey": "unused"}]),
            json!([]),
            json!(7),
            json!("main"),
        ] {
            assert_eq!(
                keys_ok(&json!({"providers": providers}), "f", |_| true),
                Err("models.json: providers is not a map of provider names (see f)".to_string()),
                "{providers}"
            );
        }
        assert_eq!(keys_ok(&json!({"providers": null}), "f", |_| false), Ok(()));
        assert_eq!(keys_ok(&json!({}), "f", |_| false), Ok(()));
    }

    #[test]
    fn main_answers_and_the_backup_keys_go() {
        let (done, moved) = resolved(TWO, &two_used(), &only("http://m/")).unwrap();
        assert_eq!(
            done.dump(),
            r#"{"providers":{"main":{"baseUrl":"http://m/v1","apiKey":"$TEHAS_MODEL_KEY_MAIN","models":[{"id":"big","cost":0.10}]},"word":{"baseUrl":"http://w/v1","apiKey":"unused"}},"z":1}"#
        );
        assert!(moved.is_empty());
    }

    #[test]
    fn main_is_down_and_the_backup_takes_its_place() {
        let (done, moved) = resolved(TWO, &two_used(), &only("http://b/")).unwrap();
        assert_eq!(
            done.dump(),
            r#"{"providers":{"main":{"baseUrl":"http://b/v1","apiKey":"${TEHAS_MODEL_KEY_FLEET}","models":[{"id":"big","cost":0.10}]},"word":{"baseUrl":"http://w/v1","apiKey":"unused"}},"z":1}"#
        );
        assert_eq!(moved, ["main"]);
    }

    #[test]
    fn the_providers_moved_keep_the_order_of_the_file() {
        let text = r#"{"providers":{
          "z":{"baseUrl":"http://m/v1","backupBaseUrl":"http://b/v1"},
          "a":{"baseUrl":"http://m/v1","backupBaseUrl":"http://b/v1"}}}"#;
        let used = [
            ("a".to_string(), "big".to_string()),
            ("z".to_string(), "big".to_string()),
        ];
        let (_, moved) = resolved(text, &used, &only("http://b/")).unwrap();
        assert_eq!(moved, ["z", "a"]);
    }

    #[test]
    fn both_down_stays_on_main() {
        let (done, moved) = resolved(TWO, &two_used(), &only("x/")).unwrap();
        assert!(done.dump().contains(r#""baseUrl":"http://m/v1""#));
        assert!(moved.is_empty());
    }

    #[test]
    fn no_call_is_made_without_a_backup() {
        let text = r#"{"providers":{"word":{"baseUrl":"http://w/v1","apiKey":"unused"}}}"#;
        let (done, _) = resolved(text, &two_used(), &|_, _| panic!("no call")).unwrap();
        assert_eq!(done.dump(), text);
    }

    #[test]
    fn what_no_provider_list_can_be_read_in_is_refused() {
        let no = |_: &[String], _: &str| down();
        assert!(resolved("[]", &[], &no).is_none());
        assert!(resolved(r#"{"providers":{"a":7}}"#, &[], &no).is_none());
        assert!(resolved(r#"{"providers":[7]}"#, &[], &no).is_none());
        assert!(resolved("not json", &[], &no).is_none());
    }

    #[test]
    fn a_list_of_providers_loses_its_backup_keys_and_moves_nothing() {
        let text = r#"{"providers":[{"baseUrl":"m","backupBaseUrl":"b"}]}"#;
        let (done, moved) = resolved(text, &[], &|_, _| panic!("no call")).unwrap();
        assert_eq!(done.dump(), r#"{"providers":[{"baseUrl":"m"}]}"#);
        assert!(moved.is_empty());
    }

    #[test]
    fn the_models_of_a_provider_are_the_agents_each_once() {
        let env_of = |k: &str| {
            match k {
                "PI_ENSEMBLE_SUBAGENT_PROVIDER"
                | "PI_ENSEMBLE_PROVIDER_OPS"
                | "PI_ENSEMBLE_PROVIDER_EXPLORE" => "p",
                "PI_ENSEMBLE_SUBAGENT_MODEL" | "PI_ENSEMBLE_MODEL_EXPLORE" => "one",
                "PI_ENSEMBLE_MODEL_OPS" => "two",
                "PI_ENSEMBLE_MODEL_DEVELOPER" => "three",
                "PI_ENSEMBLE_PROVIDER_DEVELOPER" => "q",
                _ => "",
            }
            .to_string()
        };
        let pair = |p: &str, m: &str| (p.to_string(), m.to_string());
        assert_eq!(
            used_from(env_of),
            [pair("p", "one"), pair("q", "three"), pair("p", "two")]
        );
    }

    #[test]
    fn a_key_named_by_a_variable_is_a_header() {
        let set = |_: &str| "s3cret".to_string();
        let want = "header = \"Authorization: Bearer s3cret\"\n";
        assert_eq!(auth_from("$TEHAS_MODEL_KEY_MAIN", set), want);
        assert_eq!(auth_from("${TEHAS_MODEL_KEY_MAIN}", set), want);
    }

    #[test]
    fn the_installed_list_is_compared_with_the_instance_s_by_url_and_key() {
        let read = |v: Value| ModelFile { json: v };
        let one = |url: &str, key: &str| {
            read(json!({"providers": {"p": {"baseUrl": url, "apiKey": key}}}))
        };
        let (k, l) = ("$TEHAS_MODEL_KEY_MAIN", "$TEHAS_MODEL_KEY_FLEET");
        let at_a = one("http://a/v1", k);
        assert_eq!(
            in_force(&at_a, &one("http://a/v1", "${TEHAS_MODEL_KEY_MAIN}")),
            Ok(())
        );
        assert_eq!(in_force(&at_a, &one("http://b/v1", k)), Err("p".into()));
        assert_eq!(in_force(&at_a, &one("http://a/v1", l)), Err("p".into()));
        assert_eq!(in_force(&at_a, &read(Value::Null)), Err("p".into()));
        // An endpoint with no token is asked with none: nothing to hold back.
        assert_eq!(
            in_force(&one("http://a/v1", "unused"), &one("http://b/v1", k)),
            Ok(())
        );
        // The backup counts as the main one does, with the main key where it
        // names none.
        let two = |backup: &str| {
            read(
                json!({"providers": {"p": {"baseUrl": "http://a/v1", "apiKey": k, "backupBaseUrl": backup}}}),
            )
        };
        assert_eq!(in_force(&two("http://b/v1"), &two("http://b/v1")), Ok(()));
        assert_eq!(
            in_force(&two("http://b/v1"), &two("http://c/v1")),
            Err("p".into())
        );
        assert_eq!(in_force(&two("http://b/v1"), &at_a), Err("p".into()));
    }

    #[test]
    fn a_model_s_own_url_and_a_header_s_token_count_as_the_provider_s_do() {
        let k = "$TEHAS_MODEL_KEY_MAIN";
        let list = |provider: Value| ModelFile {
            json: json!({"providers": {"p": provider}}),
        };
        let own_url = |url: &str| {
            list(
                json!({"baseUrl": "http://a/v1", "apiKey": k, "models": [{"id": "m", "baseUrl": url}]}),
            )
        };
        let alone = |url: &str| list(json!({"apiKey": k, "models": [{"id": "m", "baseUrl": url}]}));
        let header = |url: &str| {
            list(
                json!({"baseUrl": url, "apiKey": "unused", "headers": {"X-Key": "k ${TEHAS_MODEL_KEY_MAIN}"}}),
            )
        };
        let of_model = |url: &str| {
            list(
                json!({"apiKey": "unused", "models": [{"id": "m", "baseUrl": url, "headers": {"X-Key": k}}]}),
            )
        };
        let shapes: [&dyn Fn(&str) -> ModelFile; 4] = [&own_url, &alone, &header, &of_model];
        for (n, shape) in shapes.into_iter().enumerate() {
            let (old, new) = (shape("http://old/v1"), shape("http://new/v1"));
            assert_eq!(in_force(&old, &shape("http://old/v1")), Ok(()), "shape {n}");
            assert_eq!(in_force(&old, &new), Err("p".into()), "shape {n}");
        }
        // Lists that differ in one header alone.
        let extra = |text: &str| {
            list(json!({"baseUrl": "http://a/v1", "apiKey": k, "headers": {"X-Key": text}}))
        };
        let fleet = extra("$TEHAS_MODEL_KEY_FLEET");
        assert_eq!(in_force(&fleet, &fleet), Ok(()));
        for other in ["$TEHAS_MODEL_KEY_MAIN", "word"] {
            assert_eq!(in_force(&fleet, &extra(other)), Err("p".into()), "{other}");
        }
        assert_eq!(in_force(&extra("word"), &extra("another")), Ok(()));
        assert_eq!(
            in_force(&list(json!({"apiKey": k})), &list(json!({}))),
            Err("p".into())
        );
    }

    #[test]
    fn the_command_that_puts_the_settings_in_use_is_the_one_of_this_host() {
        let d = crate::testdir::TestDir::new("put-in-use");
        let home = d.join("te has");
        let said = |line: &str| {
            put_in_use(&|name| match line.split_once('=') {
                Some((n, value)) if n == name => value.to_string(),
                _ if name == "TEHAS_HOME" => home.display().to_string(),
                _ => String::new(),
            })
        };
        assert!(said("").starts_with("run the install.sh of the release or the checkout"));
        for tree in ["platform", "versions/v9"] {
            fs::create_dir_all(home.join(tree)).unwrap();
            fs::write(home.join(tree).join("install.sh"), "").unwrap();
        }
        let of = |tree: &str| format!("run: '{}/{tree}/install.sh'", home.display());
        assert_eq!(said(""), of("platform"));
        std::os::unix::fs::symlink("versions/v9", home.join("current")).unwrap();
        assert_eq!(said(""), of("current"));
        assert_eq!(said("TEHAS_UPDATE_FROM=git"), of("platform"));
        for name in ["TEHAS_MANAGER_NAME", "TEHAS_MANAGER_VERSION"] {
            assert!(
                said(&format!("{name}=x")).ends_with(": sudo industry factory create <name>"),
                "{name}"
            );
        }
    }

    #[test]
    fn a_word_or_an_unset_variable_sends_nothing() {
        assert_eq!(auth_from("unused", |_| "s3cret".into()), "");
        assert_eq!(auth_from("$TEHAS_MODEL_KEY_MAIN", |_| String::new()), "");
    }

    #[test]
    fn a_key_stays_inside_its_quoted_header() {
        assert_eq!(
            auth_from("$K", |_| r#"a"b\c"#.into()),
            "header = \"Authorization: Bearer a\\\"b\\\\c\"\n"
        );
        assert_eq!(auth_from("$K", |_| "a\"\nurl = \"x".into()), "");
        assert_eq!(auth_from("$K", |_| "a\rb".into()), "");
    }
}
