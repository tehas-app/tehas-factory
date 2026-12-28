//! The adapter of the ports' [`ModelServer`]: the one place that knows the
//! server's paths, its documents and how curl says that it failed.

use super::{auth, config_line, NoAnswer};
use serde_json::{json, Value};
use std::time::Duration;
use tehas_ports::{ModelEndpoint, ModelServer, NoModels};

/// A png of one pixel, the picture a model is asked to read.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// A model server asked through curl. Each program that asks runs curl its
/// own way, so it hands in the run: the arguments, the text on standard
/// input, and how long curl may take before the caller may end it.
pub struct CurlModels<F> {
    run: F,
    seconds: u64,
}

impl<F> CurlModels<F>
where
    F: Fn(&[String], &str, Duration) -> Result<String, NoAnswer>,
{
    /// The server asked by `run`, with 10 seconds for a list.
    pub fn new(run: F) -> Self {
        Self { run, seconds: 10 }
    }

    /// The same with `seconds` for a list.
    pub fn list_within(self, seconds: u64) -> Self {
        Self { seconds, ..self }
    }
}

// `-g` in both requests: a bracket or a brace in an address is that sign, and
// no range of addresses.
impl<F> ModelServer for CurlModels<F>
where
    F: Fn(&[String], &str, Duration) -> Result<String, NoAnswer>,
{
    fn offered(&self, at: &ModelEndpoint) -> Result<Vec<String>, NoModels> {
        let config = config(at, "/models").ok_or(NoModels::Silent)?;
        let args = ["-fsS", "-g", "-K", "-", "-m", &self.seconds.to_string()].map(String::from);
        let out = (self.run)(&args, &config, Duration::from_secs(self.seconds + 5))
            .map_err(|e| why(&e))?;
        let list: Value = serde_json::from_str(&out).unwrap_or(Value::Null);
        match list.get("data").and_then(Value::as_array) {
            Some(data) if !data.is_empty() => Ok(data
                .iter()
                .filter_map(|x| x.get("id")?.as_str().map(String::from))
                .collect()),
            Some(_) => Err(NoModels::Empty),
            None => Err(NoModels::NoList),
        }
    }

    fn reads_image(&self, at: &ModelEndpoint, model: &str) -> bool {
        let body = json!({"model": model, "max_tokens": 1, "messages": [{"role": "user", "content": [
            {"type": "text", "text": "."},
            {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{PIXEL}")}}]}]});
        let Some(config) = config(at, "/chat/completions") else {
            return false;
        };
        let config = format!(
            "{config}data = {}\n",
            serde_json::to_string(&body.to_string()).unwrap_or_default()
        );
        let args = [
            "-fsS",
            "-g",
            "-K",
            "-",
            "-m",
            "30",
            "-H",
            "Content-Type: application/json",
        ]
        .map(String::from);
        (self.run)(&args, &config, Duration::from_secs(35)).is_ok()
    }
}

/// What curl reads on standard input to ask `at` for `path`: the address and
/// the key. None for an address or a held key no line of it can hold.
fn config(at: &ModelEndpoint, path: &str) -> Option<String> {
    let url = config_line("url", &format!("{}{path}", at.url))?;
    let key = match at.held() {
        Some(token) => config_line("header", &format!("Authorization: Bearer {token}"))?,
        None => auth(&at.key),
    };
    Some(url + &key)
}

/// A failed run of curl in the port's words. Under `-f` an HTTP error is
/// curl's exit 22, and only the code is taken from what curl said.
fn why(e: &NoAnswer) -> NoModels {
    match e {
        NoAnswer::NotRun => NoModels::NotAsked,
        NoAnswer::Failed(Some(22), err) => {
            let code: String = err
                .split_once("returned error: ")
                .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
                .unwrap_or_default();
            match code.parse().ok().filter(|_| code.len() == 3) {
                Some(status @ (401 | 403)) => NoModels::KeyRefused(status),
                Some(status @ 404) => NoModels::NotThere(status),
                status => NoModels::Refused(status),
            }
        }
        NoAnswer::Failed(Some(3), _) => NoModels::BadAddress,
        NoAnswer::Failed(Some(6), _) => NoModels::NoHost,
        NoAnswer::Failed(Some(7), _) => NoModels::NoConnection,
        NoAnswer::Failed(Some(28), _) => NoModels::Late,
        NoAnswer::Failed(..) => NoModels::Silent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_list_is_asked_for_with_the_address_and_the_key_on_standard_input() {
        let seen = RefCell::new(Vec::new());
        let server = CurlModels::new(|args: &[String], input: &str, limit| {
            seen.borrow_mut()
                .push((args.join(" "), input.to_string(), limit));
            Ok(r#"{"data":[{"id":"a"},{"name":"x"},{"id":"b"}]}"#.to_string())
        });
        let at = ModelEndpoint::new("http://m/v1", "k");
        assert_eq!(server.offered(&at).unwrap(), ["a", "b"]);
        let (args, input, limit) = seen.take().remove(0);
        assert_eq!(args, "-fsS -g -K - -m 10");
        assert_eq!(
            input,
            format!("url = \"http://m/v1/models\"\n{}", auth("k"))
        );
        assert_eq!(limit, Duration::from_secs(15));
    }

    #[test]
    fn an_answer_that_is_no_list_is_not_an_empty_one() {
        let end = |out: &str| {
            CurlModels::new(|_: &[String], _: &str, _| Ok(out.to_string()))
                .offered(&ModelEndpoint::new("http://m/v1", ""))
        };
        assert_eq!(end(r#"{"data":[]}"#), Err(NoModels::Empty));
        for out in ["", "<html></html>", "{}", r#"{"data":null}"#, "[]"] {
            assert_eq!(end(out), Err(NoModels::NoList), "{out}");
        }
    }

    #[test]
    fn an_address_is_one_quoted_line_or_is_not_asked() {
        let seen = RefCell::new(Vec::new());
        let server = CurlModels::new(|args: &[String], input: &str, _| {
            seen.borrow_mut().push((args.join(" "), input.to_string()));
            Ok(r#"{"data":[{"id":"a"}]}"#.to_string())
        });
        let at = |url: &str| ModelEndpoint::new(url, "k");
        assert!(server.offered(&at(r#"http://m/"\"#)).is_ok());
        assert!(server.reads_image(&at("http://m/v1"), "a"));
        let asked = seen.take();
        assert_eq!(asked[0].1, "url = \"http://m/\\\"\\\\/models\"\n");
        assert!(!asked[1].0.contains("http://"), "{}", asked[1].0);
        assert!(asked[1]
            .1
            .starts_with("url = \"http://m/v1/chat/completions\"\n"));
        // A line end would start a line of curl's config of its own.
        let split = at("http://m/v1\noutput = \"x\"");
        assert_eq!(server.offered(&split), Err(NoModels::Silent));
        assert!(!server.reads_image(&split, "a"));
        assert_eq!(seen.take(), []);
    }

    #[test]
    fn a_held_key_is_one_quoted_line_and_a_list_may_have_more_time() {
        let seen = RefCell::new(Vec::new());
        let server = CurlModels::new(|args: &[String], input: &str, limit| {
            seen.borrow_mut()
                .push((args.join(" "), input.to_string(), limit));
            Ok(r#"{"data":[{"id":"a"}]}"#.to_string())
        })
        .list_within(30);
        let held = |token: &str| server.offered(&ModelEndpoint::holding("http://m/v1", token));
        assert!(held(r#"a"b\"#).is_ok());
        let (args, input, limit) = seen.take().remove(0);
        assert_eq!(args, "-fsS -g -K - -m 30");
        assert_eq!(
            input,
            "url = \"http://m/v1/models\"\nheader = \"Authorization: Bearer a\\\"b\\\\\"\n"
        );
        assert_eq!(limit, Duration::from_secs(35));
        assert_eq!(held("a\noutput = x"), Err(NoModels::Silent));
        assert!(seen.take().is_empty());
    }

    #[test]
    fn a_failed_run_is_told_by_its_exit_and_the_code_in_its_words() {
        let failed = |status, err: &str| why(&NoAnswer::Failed(status, err.into()));
        let said = "curl: (22) The requested URL returned error: 401\n";
        assert!(matches!(failed(Some(22), said), NoModels::KeyRefused(_)));
        let gone = said.replace("401", "404");
        assert!(matches!(failed(Some(22), &gone), NoModels::NotThere(_)));
        let busy = said.replace("401", "503");
        assert!(matches!(
            failed(Some(22), &busy),
            NoModels::Refused(Some(_))
        ));
        assert_eq!(failed(Some(22), ""), NoModels::Refused(None));
        assert_eq!(failed(Some(28), "curl: (28) timed out"), NoModels::Late);
        assert_eq!(failed(Some(3), "curl: (3) bad"), NoModels::BadAddress);
        assert_eq!(failed(Some(6), "curl: (6) no host"), NoModels::NoHost);
        assert_eq!(failed(Some(7), "curl: (7) no"), NoModels::NoConnection);
        assert_eq!(failed(Some(60), "curl: (60) no"), NoModels::Silent);
        assert_eq!(failed(None, ""), NoModels::Silent);
        assert_eq!(why(&NoAnswer::NotRun), NoModels::NotAsked);
    }
}
