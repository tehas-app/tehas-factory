//! Pi's two files as an agent is given them that may hold no key: written anew
//! from the fields named here, never copied. What the host's file holds beside
//! them, a header, a key, a name of a field nobody knew, is not in the new one,
//! and its texts come back apart, to be looked for in what the agent leaves.
//!
//! Written through as they stand are the host and the port of the endpoint, the
//! parts of its path that `PATH_WORDS` and a version make, and the id of the
//! model: a key that stands in one of these is given to the agent. Numbers, ids
//! and names of models are in no list of what was left out, since they are in
//! ordinary text; a field's name and what is taken from a variable or a command
//! are not there either.
//!
//! What was left out, of the other providers too, is searched for whole: a piece
//! of it is not found, but for a long part of an address behind its host and a
//! long word behind a space (`spelled` of the cycle).
//!
//! A list that cannot be written anew without a key, or that does not say it
//! needs none, is refused with a reason.

use crate::jq::{obj, J};

/// A file written anew.
pub struct Plain {
    pub text: String,
    /// The texts of the host's file that are not in it.
    pub left_out: Vec<String>,
}

/// The words for "no key" that a provider's `apiKey` may be, in any case.
const FILLERS: [&str; 9] = [
    "unused",
    "none",
    "dummy",
    "empty",
    "ollama",
    "no-key",
    "not-needed",
    "placeholder",
    "sk-no-key-required",
];

/// The key the agent is given.
const FILLER: &str = "unused";

const APIS: [&str; 4] = [
    "openai-completions",
    "openai-responses",
    "anthropic-messages",
    "google-generative-ai",
];

/// The parts of an address that name an API and no account.
const PATH_WORDS: [&str; 12] = [
    "api",
    "openai",
    "anthropic",
    "inference",
    "llm",
    "models",
    "compatible-mode",
    "chat",
    "coding",
    "paas",
    "engines",
    "serving",
];

const NUMBERS: [&str; 2] = ["contextWindow", "maxTokens"];

const SAMPLING: [&str; 8] = [
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "presence_penalty",
    "frequency_penalty",
    "repetition_penalty",
    "seed",
];

const SWITCHES: [&str; 14] = [
    "supportsStore",
    "supportsDeveloperRole",
    "supportsReasoningEffort",
    "supportsUsageInStreaming",
    "supportsFinishReason",
    "supportsStrictMode",
    "supportsTemperature",
    "supportsMaxOutputTokens",
    "requiresToolResultName",
    "requiresAssistantAfterToolResult",
    "requiresNonNullAssistantContent",
    "requiresToolsWithToolHistory",
    "requiresThinkingAsText",
    "requiresReasoningContentOnAssistantMessages",
];

/// The fields of `compat` that take one of some words.
const WORDS: [(&str, &[&str]); 3] = [
    ("maxTokensField", &["max_completion_tokens", "max_tokens"]),
    (
        "thinkingTokenBudgetField",
        &[
            "thinking_token_budget",
            "thinking_budget",
            "thinking_budget_tokens",
        ],
    ),
    (
        "thinkingFormat",
        &[
            "openai",
            "openrouter",
            "deepseek",
            "ant-ling",
            "together",
            "baseten",
            "zai",
            "qwen",
            "chat-template",
            "qwen-chat-template",
            "string-thinking",
        ],
    ),
];

/// The numbers of Pi's settings.json that say how long it tries.
const TRIES: [&[&str]; 7] = [
    &["httpIdleTimeoutMs"],
    &["retry", "maxRetries"],
    &["retry", "baseDelayMs"],
    &["retry", "maxAgentDelayMs"],
    &["retry", "provider", "timeoutMs"],
    &["retry", "provider", "maxRetries"],
    &["retry", "provider", "maxRetryDelayMs"],
];

/// Every text of `of`, at any depth, that can be a secret: none of a variable or
/// a command, no number, and no id or name.
fn texts(of: &J, into: &mut Vec<String>) {
    match of {
        J::Str(s) if !s.starts_with(['$', '!']) => into.push(s.clone()),
        J::Arr(list) => list.iter().for_each(|v| texts(v, into)),
        J::Obj(fields) => {
            for (name, value) in fields {
                let shown = matches!(name.as_str(), "id" | "name") && value.as_str().is_some();
                if !shown {
                    texts(value, into);
                }
            }
        }
        _ => {}
    }
}

/// `new` printed, and the texts of `old` that it does not hold and that are no
/// word of this module.
fn plain(new: &J, old: &J) -> Plain {
    let (mut kept, mut all) = (vec![], vec![]);
    texts(new, &mut kept);
    texts(old, &mut all);
    let word = |s: &str| {
        APIS.contains(&s)
            || FILLERS.contains(&s.to_ascii_lowercase().as_str())
            || WORDS.iter().any(|(_, words)| words.contains(&s))
    };
    all.retain(|s| !kept.contains(s) && !word(s));
    Plain {
        text: format!("{}\n", new.pretty()),
        left_out: all,
    }
}

/// The fields of `from` that `names` lists and `fits` takes.
fn fields<'a>(from: &J, names: &[&'a str], fits: fn(&J) -> bool) -> Vec<(&'a str, J)> {
    let found = names.iter().map(|n| (*n, from.get(n).clone()));
    found.filter(|(_, v)| fits(v)).collect()
}

fn number(v: &J) -> bool {
    v.as_f64().is_some() && matches!(v, J::Num(_))
}

fn switch(v: &J) -> bool {
    matches!(v, J::Bool(_))
}

/// An address that is a host and the plain path of an API.
fn plain_address(url: &str) -> Result<(), &'static str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("the address of the model's endpoint is no http address")?;
    if rest.contains(['@', '?', '#', '%', '\\', '$']) {
        return Err("the address of the model's endpoint has an account or a query in it, which can be a key");
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    // A port is digits, behind a name, an address or an IPv6 one in brackets.
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) if !port.contains(']') => (name, port),
        _ => (host, "80"),
    };
    let sign = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-');
    let named = match name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
        Some(six) => six.parse::<std::net::Ipv6Addr>().is_ok(),
        None => !name.is_empty() && name.bytes().all(sign),
    };
    let ported = (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit());
    if !named || !ported {
        return Err("the address of the model's endpoint names no host");
    }
    let version = |part: &str| {
        let digits = part.strip_prefix('v').unwrap_or("");
        let digits = digits.strip_suffix("beta").unwrap_or(digits);
        (1..=2).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    };
    let plain = |part: &str| part.is_empty() || version(part) || PATH_WORDS.contains(&part);
    if path.split('/').all(plain) {
        Ok(())
    } else {
        Err("the path of the model's endpoint has a part that can be a key")
    }
}

/// The provider `name` of the list, or the only one with `model` when it is
/// empty, and its entry of that model.
fn chosen<'a>(
    list: &'a [(String, J)],
    name: &str,
    model: &str,
) -> Result<(&'a str, &'a J, &'a J), &'static str> {
    let entry = |p: &'a J| {
        let models = p.get("models").items();
        models.iter().find(|m| m.get("id").as_str() == Some(model))
    };
    let mut found = list
        .iter()
        .filter(|(n, _)| name.is_empty() || n == name)
        .filter_map(|(n, p)| Some((n.as_str(), p, entry(p)?)));
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        (Some(_), Some(_)) => Err("more than one provider of the model list has the model"),
        _ => Err("the model list does not name the provider and the model of the run"),
    }
}

/// A models.json with the one provider and the one model of a run, and a word
/// in the place of a key.
pub fn models(text: &str, provider: &str, model: &str) -> Result<Plain, &'static str> {
    let file =
        J::parse_once(text).ok_or("the model list cannot be read, or names a field twice")?;
    let J::Obj(list) = file.get("providers") else {
        return Err("the model list has no providers");
    };
    let (name, provider, model) = chosen(list, provider, model)?;
    if [provider, model]
        .iter()
        .any(|of| !of.get("headers").is_empty())
    {
        return Err("the model's endpoint is asked with a header of its own, which can be a key");
    }
    match provider.get("apiKey").as_str() {
        Some(key) if key.starts_with('!') || key.contains('$') => {
            return Err("the model's endpoint needs a key, and nothing can keep it from what the agent reads yet");
        }
        Some(key) if FILLERS.contains(&key.to_ascii_lowercase().as_str()) => {}
        Some(_) => return Err("the model list has a key written in it"),
        None => return Err("the model list does not say whether the model's endpoint needs a key"),
    }
    let of = |field: &str| model.get(field).as_str().or(provider.get(field).as_str());
    let url = of("baseUrl").ok_or("the model list gives the model's endpoint no address")?;
    plain_address(url)?;
    let api = of("api")
        .filter(|a| APIS.contains(a))
        .ok_or("the model list names no API that is known for the model")?;

    let mut entry = vec![("id", model.get("id").clone())];
    entry.extend(fields(model, &["reasoning"], switch));
    entry.extend(fields(model, &NUMBERS, number));
    let kinds: Vec<J> = ["text", "image"]
        .iter()
        .map(|kind| J::str(*kind))
        .filter(|kind| model.get("input").items().contains(kind))
        .collect();
    if !kinds.is_empty() {
        entry.push(("input", J::Arr(kinds)));
    }
    let sampling = fields(model.get("samplingParams"), &SAMPLING, number);
    if !sampling.is_empty() {
        entry.push(("samplingParams", obj(sampling)));
    }
    // The model's own answer stands before its provider's.
    let mut compat: Vec<(&str, J)> = vec![];
    for from in [model.get("compat"), provider.get("compat")] {
        let mut found = fields(from, &SWITCHES, switch);
        for (field, words) in WORDS {
            let word = from.get(field).as_str().filter(|w| words.contains(w));
            found.extend(word.map(|w| (field, J::str(w))));
        }
        found.retain(|(n, _)| !compat.iter().any(|(have, _)| have == n));
        compat.extend(found);
    }
    if !compat.is_empty() {
        entry.push(("compat", obj(compat)));
    }
    let made = obj(vec![
        ("baseUrl", J::str(url)),
        ("api", J::str(api)),
        ("apiKey", J::str(FILLER)),
        ("models", J::Arr(vec![obj(entry)])),
    ]);
    let new = obj(vec![("providers", obj(vec![(name, made)]))]);
    Ok(plain(&new, &file))
}

/// Pi's settings.json with nothing but how long it tries.
pub fn settings(text: &str) -> Result<Plain, &'static str> {
    let file = J::parse_once(text).ok_or("Pi's settings cannot be read, or name a field twice")?;
    let at = |path: &[&str]| Some(file.at(path).clone()).filter(number);
    let under = |front: &[&str]| -> Vec<(&str, J)> {
        let of = TRIES.iter().filter(|p| p.len() == front.len() + 1);
        of.filter(|p| p.starts_with(front))
            .filter_map(|p| Some((*p.last()?, at(p)?)))
            .collect()
    };
    let mut retry = under(&["retry"]);
    retry.push(("provider", obj(under(&["retry", "provider"]))));
    let mut new = under(&[]);
    new.push(("retry", obj(retry)));
    Ok(plain(&obj(new), &file))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "made-up-0123456789abcdef";

    fn list(provider: &str) -> String {
        format!(r#"{{"providers": {{"p": {provider}}}}}"#)
    }

    /// A provider with these fields before its model.
    fn with(fields: &str) -> String {
        list(&format!(r#"{{{fields}, "models": [{{"id": "m"}}]}}"#))
    }

    fn why(text: &str) -> &'static str {
        models(text, "p", "m").err().unwrap_or("taken")
    }

    const OPEN: &str =
        r#""baseUrl": "http://m:8080/v1", "api": "openai-completions", "apiKey": "unused""#;

    #[test]
    fn a_list_is_written_anew_from_the_fields_that_are_known() {
        let text = format!(
            r#"{{"$schema": "https://schema.example/a", "note": "{KEY}-note",
            "providers": {{
              "other": {{"baseUrl": "https://o/v1", "apiKey": "{KEY}", "models": [{{"id": "m2"}}]}},
              "keyed": {{"baseUrl": "https://k/v1", "apiKey": "$TEHAS_MODEL_KEY_MAIN"}},
              "p": {{{OPEN}, "backupApiKey": "{KEY}-backup", "name": "A name",
                "compat": {{"supportsStore": false, "thinkingFormat": "{KEY}-word", "odd": true}},
                "models": [{{"id": "other"}}, {{"id": "m", "name": "Shown", "reasoning": true,
                  "contextWindow": 1000, "maxTokens": "{KEY}-tokens", "input": ["text", "{KEY}-kind"],
                  "samplingParams": {{"top_p": 0.80, "user": "{KEY}-user"}},
                  "compat": {{"maxTokensField": "max_tokens", "supportsStore": true}}}}]}}}}}}"#
        );
        let made = models(&text, "p", "m").ok().unwrap();
        let want = r#"{"providers":{"p":{"baseUrl":"http://m:8080/v1","api":"openai-completions","apiKey":"unused","models":[{"id":"m","reasoning":true,"contextWindow":1000,"input":["text"],"samplingParams":{"top_p":0.80},"compat":{"supportsStore":true,"maxTokensField":"max_tokens"}}]}}}"#;
        assert_eq!(J::parse(&made.text).unwrap().dump(), want);
        // Every other text comes back, to be looked for.
        for left in ["", "-note", "-backup", "-word", "-tokens", "-kind", "-user"] {
            let left = format!("{KEY}{left}");
            assert!(made.left_out.contains(&left), "{left}");
        }
        // A variable, a number, an id and a name are none of them.
        for no in [
            "$TEHAS_MODEL_KEY_MAIN",
            "m2",
            "other",
            "Shown",
            "A name",
            "1000",
        ] {
            assert!(!made.left_out.contains(&no.to_string()), "{no}");
        }
        // The one provider with the model is found without its name.
        assert!(models(&text, "", "m").is_ok());
    }

    #[test]
    fn a_list_that_holds_or_needs_a_key_is_refused() {
        assert_eq!(why(&with(OPEN)), "taken");
        let url = |u: &str| with(&OPEN.replace("http://m:8080/v1", u));
        let key = |k: &str| with(&OPEN.replace(r#""unused""#, k));
        let more = |f: &str| with(&format!("{OPEN}, {f}"));
        for (text, part) in [
            (key(r#""$TEHAS_MODEL_KEY_MAIN""#), "needs a key"),
            (key(r#""!cat /a/key""#), "needs a key"),
            (key(r#""abc1234""#), "written in it"),
            (key("1234567890123456"), "does not say"),
            (
                with(r#""baseUrl": "http://m/v1", "api": "openai-completions""#),
                "does not say",
            ),
            (more(r#""apiKey": "unused""#), "twice"),
            (
                more(&format!(r#""headers": {{"X-Auth": "{KEY}"}}"#)),
                "a header",
            ),
            (more(r#""headers": {"X-Auth": ["a"]}"#), "a header"),
            (url("http://a:b@m/v1"), "an account or a query"),
            (
                url(&format!("http://m/v1?key={KEY}")),
                "an account or a query",
            ),
            (url(&format!("http://m/v1#{KEY}")), "an account or a query"),
            (url(&format!("http://m/{KEY}/v1")), "the path"),
            (url("file:///a"), "no http"),
            (url("http:///v1"), "no host"),
            (url(&format!("http://m:{KEY}/v1")), "no host"),
            (url("http://m:/v1"), "no host"),
            (url("http://[made-up]/v1"), "no host"),
            (with(&OPEN.replace("openai-completions", "mine")), "no API"),
            (list("{}"), "does not name"),
            ("{}".into(), "no providers"),
            ("nothing".into(), "cannot be read"),
        ] {
            assert!(
                why(&text).contains(part),
                "{part}: {} for {text}",
                why(&text)
            );
        }
        let on_model =
            format!(r#"{{{OPEN}, "models": [{{"id": "m", "headers": {{"X-A": "b"}}}}]}}"#);
        assert!(why(&list(&on_model)).contains("a header"));
        // The address of the model itself is the one that is judged.
        let own = |u: &str| {
            let model = format!(r#"{{"id": "m", "baseUrl": "{u}"}}"#);
            list(&format!(r#"{{{OPEN}, "models": [{model}]}}"#))
        };
        assert!(why(&own(&format!("http://m2/v1?key={KEY}"))).contains("a query"));
        let made = models(&own("http://m2/v1"), "p", "m").ok().unwrap();
        assert!(made.text.contains("http://m2/v1") && !made.text.contains("m:8080"));
        assert_eq!(why(&url("http://[::1]:8080/v1")), "taken");
        assert!(models(&with(OPEN), "q", "m").is_err());
        assert!(models(&with(OPEN), "p", "other").is_err());
        let two = r#"{"providers": {"p": {"models": [{"id": "m"}]},
            "q": {"models": [{"id": "m"}]}}}"#;
        assert!(models(two, "", "m")
            .err()
            .unwrap()
            .contains("more than one"));
    }

    #[test]
    fn the_settings_keep_how_long_pi_tries() {
        let text = include_str!("../../../../host/pi/settings.json");
        let made = settings(text).ok().unwrap();
        let new = J::parse(&made.text).unwrap();
        let old = J::parse(text).unwrap();
        for path in TRIES {
            assert!(!new.at(path).is_null(), "{path:?}");
            assert_eq!(new.at(path), old.at(path), "{path:?}");
        }
        let odd = format!(r#"{{"retry": {{"maxRetries": "{KEY}"}}, "shellPath": "{KEY}-2"}}"#);
        let made = settings(&odd).ok().unwrap();
        assert!(!made.text.contains(KEY));
        assert_eq!(made.left_out, [KEY.to_string(), format!("{KEY}-2")]);
        assert!(settings(r#"{"a": 1, "a": 2}"#).is_err());
        assert!(settings("").is_err());
    }
}
