//! What a snapshot asks of the model endpoints and the sandbox image, as
//! the bash dispatcher asked it: mesh_check over tehas_core::models, image_ok's
//! image and model, and whether a refresh can continue. The ports' model server
//! and docker do the asking, under the bash's bounds.

use super::run::{run, run_input};
use serde_json::{json, Value};
use std::time::Duration;
use tehas_core::models::{self, host_path, CurlModels, ModelFile};
use tehas_ports::{ModelEndpoint, ModelServer};

/// The instance's providers and the models its agents use.
pub struct Models {
    pub file: ModelFile,
    /// The models the agents use: (provider, model), the subagent's first, each pair once.
    pub used: Vec<(String, String)>,
    pub provider: String,
    pub model: String,
}

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

impl Models {
    pub fn read() -> Models {
        let file = ModelFile::read(&host_path());
        let used = models::used();
        Models {
            file,
            used,
            provider: env("PI_ENSEMBLE_SUBAGENT_PROVIDER"),
            model: env("PI_ENSEMBLE_SUBAGENT_MODEL"),
        }
    }
}

/// The model server, asked through curl under this program's bounds and
/// without the account's `~/.curlrc`.
pub fn server() -> impl ModelServer {
    CurlModels::new(|args: &[String], input: &str, bound| {
        let own = [&["-q".to_string()], args].concat();
        let r = run_input("curl", &own, Some(input), bound);
        models::answered(r.status, r.out, r.err)
    })
}

/// What mesh_check settles: the snapshot's endpoint ({hold, end, log}) and
/// the subagent provider's url and key, empty when none was asked.
pub fn endpoint(m: &Models, server: &dyn ModelServer) -> (Value, String, String) {
    let mut log: Vec<String> = Vec::new();
    let (mut url_used, mut key_used, mut end) = (String::new(), String::new(), String::new());
    if m.file.url(&m.provider, "main").is_empty() || m.model.is_empty() {
        return (
            json!({"hold": "", "end": "", "log": []}),
            url_used,
            key_used,
        );
    }
    let mut providers: Vec<&str> = Vec::new();
    for (p, _) in &m.used {
        if !providers.contains(&p.as_str()) {
            providers.push(p);
        }
    }
    for p in providers {
        let main = m.file.endpoint(p, "main");
        if main.url.is_empty() {
            continue;
        }
        let wanted: Vec<String> = m
            .used
            .iter()
            .filter(|(x, _)| x == p)
            .map(|(_, y)| y.clone())
            .collect();
        let why = match models::ask(server, &main, &wanted) {
            Ok(()) => {
                if p == m.provider {
                    (url_used, key_used, end) = (main.url, main.key, "main".into());
                }
                continue;
            }
            Err(w) => w,
        };
        let backup = m.file.endpoint(p, "backup");
        let hold = if backup.url.is_empty() {
            format!("holding: no resources: the model endpoint {why}")
        } else {
            match models::ask(server, &backup, &wanted) {
                Ok(()) => {
                    log.push(format!(
                        "model endpoint: provider {p} is on its backup, the main endpoint {why}"
                    ));
                    if p == m.provider {
                        (url_used, key_used, end) = (backup.url, backup.key, "backup".into());
                    }
                    continue;
                }
                Err(w2) => {
                    format!("holding: no resources: the model endpoint {why}, and its backup {w2}")
                }
            }
        };
        return (
            json!({"hold": hold, "end": end, "log": log}),
            url_used,
            key_used,
        );
    }
    (
        json!({"hold": "", "end": end, "log": log}),
        url_used,
        key_used,
    )
}

/// What image_ok asks: the sandbox image's labels, and, with an endpoint
/// asked, whether models.json says the model takes images and whether it
/// answers one.
pub fn images(m: &Models, url: &str, key: &str, server: &dyn ModelServer) -> Value {
    let image = env("PI_ENSEMBLE_IMAGE");
    let r = run(
        "docker",
        &[
            "image".into(),
            "inspect".into(),
            "--format".into(),
            "{{index .Config.Labels \"tehas.rukas\"}}|{{index .Config.Labels \"tehas.rukas.images\"}}".into(),
            image,
        ],
        Duration::from_secs(30),
    );
    let line = if r.whole() {
        r.out.lines().next().unwrap_or("").to_string()
    } else {
        String::new()
    };
    let (commit, reads) = line.split_once('|').unwrap_or((&line, ""));
    let commit = if (7..=40).contains(&commit.len())
        && commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        commit
    } else {
        ""
    };
    let reads = if matches!(reads, "0" | "1") {
        reads
    } else {
        ""
    };
    let declares = m
        .file
        .json
        .get("providers")
        .and_then(|x| x.get(&m.provider))
        .and_then(|x| x.get("models"))
        .and_then(Value::as_array)
        .is_some_and(|a| {
            a.iter().any(|x| {
                x.get("id").and_then(Value::as_str) == Some(&m.model)
                    && x.get("input")
                        .and_then(Value::as_array)
                        .is_some_and(|i| i.iter().any(|v| v == "image"))
            })
        });
    // Asked only where image_ok would ask it: a reading image, an endpoint,
    // a model that says it takes images.
    let answers = reads != "0"
        && !url.is_empty()
        && declares
        && server.reads_image(&ModelEndpoint::new(url, key), &m.model);
    json!({"rukas": reads, "commit": commit, "declares": declares, "answers": answers})
}

/// Whether the image's pi-rukas takes --continue-pr
/// natively.
pub fn continues() -> bool {
    // The poll has refused a wait it cannot read at its start; one reaching
    // here anyway asks nothing and gets no answer.
    let Ok(wait) = tehas_core::sandbox::caps_wait() else {
        return false;
    };
    let r = run(
        "docker",
        &[
            "run".into(),
            tehas_core::sandbox::NEVER_PULL.into(),
            "--rm".into(),
            "--init".into(),
            env("PI_ENSEMBLE_IMAGE"),
            "/opt/pi-rukas/bin/pi-rukas-headless".into(),
            "--capabilities".into(),
        ],
        Duration::from_secs(wait),
    );
    let caps: Value = serde_json::from_str(&r.out).unwrap_or(Value::Null);
    r.whole() && caps.pointer("/features/continuePr") == Some(&json!(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::fake::{FakeModels, ModelAsked};
    use tehas_ports::NoModels;

    fn models() -> Models {
        Models {
            file: ModelFile {
                json: json!({"providers": {
                    "p": {"baseUrl": "main", "backupBaseUrl": "backup"},
                    "q": {"baseUrl": "other"}}}),
            },
            used: [("p", "a"), ("q", "b"), ("p", "c")]
                .map(|(p, m)| (p.to_string(), m.to_string()))
                .to_vec(),
            provider: "p".into(),
            model: "a".into(),
        }
    }

    #[test]
    fn a_poll_holds_or_goes_to_the_backup_by_what_the_endpoints_offer() {
        let both = FakeModels::default()
            .offers("main", &["a", "c"])
            .offers("other", &["b"]);
        let (said, url, _) = endpoint(&models(), &both);
        assert_eq!(said, json!({"hold": "", "end": "main", "log": []}));
        assert_eq!(url, "main");
        let asked = |url: &str| ModelAsked::Offered(url.into());
        assert_eq!(both.asked(), [asked("main"), asked("other")]);

        let moved = FakeModels::default()
            .offers("main", &["a"])
            .offers("backup", &["a", "c"])
            .offers("other", &["b"]);
        let (said, url, _) = endpoint(&models(), &moved);
        assert_eq!(
            said,
            json!({"hold": "", "end": "backup", "log":
                ["model endpoint: provider p is on its backup, the main endpoint does not offer c"]})
        );
        assert_eq!(url, "backup");

        let down = FakeModels::default().fails("main", NoModels::Refused(None));
        let (said, url, _) = endpoint(&models(), &down);
        assert_eq!(
            said["hold"],
            "holding: no resources: the model endpoint refused the request, and its backup does not answer"
        );
        assert_eq!(url, "");
    }
}
