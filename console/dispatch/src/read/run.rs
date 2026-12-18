//! The programs a snapshot asks: the state store and the host's own tools,
//! each under a time bound. The poll has no gh side: the poll's calls run no
//! program of GitHub, whose reads and writes the ports alone answer. How a
//! program is run is tehas_core::call.

use serde_json::{json, Value};
use std::time::Duration;
use tehas_core::call::{self, store_executable, store_failed, store_failure, word_of, GRACE};
pub use tehas_core::call::{
    gh_env, gh_why, run, run_grace, run_grace_env, run_input, run_input_bounded, run_input_env,
    run_quiet, wait, Ran,
};
use tehas_core::verb::Verb;

/// The lock the cases of the workspace hold while they build a host: taken
/// through `no_case_clock` below by the cases of `read/build.rs` that read
/// their planted worlds, so no two of them share a directory of evidence.
/// Test-only: the lib target ships no lock a case can take.
#[cfg(test)]
static CASE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The lock of the cases that build a host of their own, held for one case:
/// the cases of `read/build.rs` take it for the whole host they plant.
#[cfg(test)]
pub(in crate::read) fn no_case_clock() -> std::sync::MutexGuard<'static, ()> {
    // The same recovery as every other lock of this module: a case that panics
    // while it holds the lock leaves the guard poisoned, and the next case is
    // not to abort for it.
    CASE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The store calls of one snapshot. The poll has no gh side: a `Calls` holds no
/// gh program, no token and no runner, and there is no road from here to a
/// program of GitHub. The reads and writes of the repository go through the
/// ports alone.
pub struct Calls {
    /// The instance's home, which `TEHAS_HOME` gives every store call: the
    /// store names its own database from it. Every caller passes it explicitly;
    /// a `Calls` built by a test that means a store of its own sets it, and one
    /// that names no home has no store to ask.
    pub home: Option<String>,
    pub bound: Duration,
    /// The bound of one store call, as tehas_core::call has it.
    pub store_bound: Duration,
    pub store: String,
}

impl Calls {
    /// The calls of a case: every field named by the case that needs one.
    pub fn idle(store_bound: Duration, store: String) -> Calls {
        Calls {
            home: std::env::var("TEHAS_HOME").ok().filter(|h| !h.is_empty()),
            bound: Duration::from_secs(30),
            store_bound,
            store,
        }
    }

    /// The calls of a snapshot read by one poll, or of the `Writer` that writes
    /// for one poll: the same bound and the same paths as `idle`. A poll builds
    /// its `Calls` this way.
    pub fn for_poll(store_bound: Duration, store: String) -> Calls {
        Calls {
            home: std::env::var("TEHAS_HOME").ok().filter(|h| !h.is_empty()),
            bound: Duration::from_secs(30),
            store_bound,
            store,
        }
    }
}

/// The request `store batch` reads: the same `READ_BOUND` the store bounds its
/// own standard input with (store/src/batch.rs). The store bounds what it is
/// given and not what it prints, and one `plan-show` of a queue may answer a
/// brief of the store's own bound, so the answer of a batch is the poll's own risk to bound:
/// what lies past the size of a legal request is not an answer anyone meant,
/// and is not read.
const BATCH_BOUND: u64 = tehas_core::file::READ_BOUND;

/// A read the poll could not make: the line it leaves in the log. The queue
/// read and the blocked candidates carry one when a read of the ports answers
/// nothing, and the snapshot marks the field the failed read spoiled.
pub struct GhFail {
    /// What the poll logs for the failed read.
    pub line: String,
}

impl Calls {
    /// The answers of several store reads, asked in one run of the store
    /// (`store batch`, #941). Each element is one call of the store, given
    /// back in the same order as `store` would have answered it, so a caller
    /// reads an answer exactly as it reads the answer of the single call. The
    /// failure of the batch as a whole is the failure of any one of its calls:
    /// one process stood for all of them, and a poll that could not ask them
    /// could not have asked one of them either.
    ///
    /// The answer is bounded as the request is: the store bounds what it reads
    /// and not what it prints, and one call of `plan-show` may print a brief of
    /// its own bound, so the whole of a queue's briefs is a legal answer of one
    /// batch. Nothing past the bound of the store's own request is read, and an
    /// answer that goes past it is the garbled answer it is.
    pub fn store_batch(&mut self, calls: &[Verb]) -> Result<Vec<Value>, Value> {
        if calls.is_empty() {
            return Ok(Vec::new());
        }
        // A `Calls` that names no home has no store to ask: the failure says so
        // rather than handing the store an empty `TEHAS_HOME` and reading its
        // refusal of the environment as the absence of the program.
        let Some(home) = self.home.clone() else {
            return Err(store_failed(
                78,
                "absent",
                "store: absent: the poll has no home to name the store's file",
            ));
        };
        let request = serde_json::Value::Array(
            calls
                .iter()
                .map(|c| serde_json::Value::Array(c.args().iter().map(|a| json!(a)).collect()))
                .collect(),
        )
        .to_string();
        // The program is tested before it runs, and the home is given to the
        // child, both as tehas_core::call does for every verb: one that is not an
        // executable file is `absent`, which is the answer a poll whose store was
        // never installed gives, and the only one it can give.
        if !store_executable(&self.store) {
            return Err(store_failed(
                78,
                "absent",
                &format!("store: absent: {} is not an executable file", self.store),
            ));
        }
        let extra = [("TEHAS_HOME", home.as_str())];
        let r = run_input_bounded(
            &self.store,
            &["batch".into()],
            Some(&request),
            self.store_bound,
            &extra,
            BATCH_BOUND,
        );
        // The exit ladder is the bash's, shared with the single call. An answer
        // past the ceiling is no answer either: the store bounds its request and
        // not what it prints, and the poll keeps neither the memory nor the
        // seconds of a queue's worth of briefs.
        if r.truncated {
            return Err(store_failed(
                78,
                "garbled",
                &format!(
                    "store: garbled: batch answered over the {BATCH_BOUND} bytes of one request"
                ),
            ));
        }
        if let Some((rc, word, line)) = store_failure("batch", &r, self.store_bound, &self.store) {
            return Err(store_failed(rc, &word, &line));
        }
        // The bash reads the answer with stderr merged, so anything there makes
        // it no answer, and the answer is one line of the shape `store` gives.
        let said: Value = if r.err.is_empty() {
            serde_json::from_str(r.out.trim()).unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        let answers = said
            .get("answers")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if said.get("api") != Some(&json!(1))
            || said.get("ok") != Some(&json!(true))
            || said.get("verb").and_then(Value::as_str) != Some("batch")
            || answers.len() != calls.len()
        {
            return Err(store_failed(
                78,
                "garbled",
                "store: garbled: batch answered 0 without its answer",
            ));
        }
        Ok(answers.into_iter().map(batch_answer).collect())
    }

    /// The store's answer to a read verb, or its failure as tehas_core::call
    /// keeps it: {failed, word, rc, line}. The home the `Calls` names is given
    /// to the store as `TEHAS_HOME`, as every other store call of the poll is:
    /// a poll exports it to its whole environment, so a `Calls` that means a
    /// store of its own cannot leave the child to inherit whatever the process
    /// carries.
    pub fn store(&mut self, call: &Verb) -> Result<Value, Value> {
        let words = call.args();
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        self.store_words(&args)
    }

    /// [`Calls::store`] in the words a call becomes: the seam the closures of
    /// `tehas_core::journal` call the store through (T5 types that seam there).
    pub(crate) fn store_words(&mut self, args: &[&str]) -> Result<Value, Value> {
        let verb = args.first().copied().unwrap_or("");
        let home = self.home.as_deref();
        let extra: Vec<(&str, &str)> = home.map(|h| ("TEHAS_HOME", h)).into_iter().collect();
        call::store_answering(&self.store, args, verb, self.store_bound, GRACE, &extra)
    }
}

/// One answer of a batch, read as the answer of that call alone: the JSON line
/// of a read, or the failure the single call gives for the same refusal. The
/// store writes a refusal into `out` as the verb's word and reason, without the
/// `store: ` its standard error carries for a single call, so the prefix is put
/// back before the word is read: a `busy` of one row stays the `busy` of rc 1
/// that skips one issue, not the garbled 78 that ends the poll.
fn batch_answer(a: Value) -> Value {
    let Some(rc) = a.get("rc").and_then(Value::as_i64) else {
        return store_failed(
            78,
            "garbled",
            "store: garbled: an answer of the batch holds no exit",
        );
    };
    let Some(text) = a.get("out").and_then(Value::as_str) else {
        return store_failed(
            78,
            "garbled",
            "store: garbled: an answer of the batch holds no line",
        );
    };
    if rc == 0 {
        return match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => store_failed(
                78,
                "garbled",
                &format!("store: garbled: a read answered no JSON: {text}"),
            ),
        };
    }
    let line = if text.starts_with("store: ") {
        text.to_string()
    } else {
        format!("store: {text}")
    };
    match word_of(&line) {
        Some(word) => store_failed(rc as i32, word, &line),
        None if rc == 1 => store_failed(
            78,
            "garbled",
            &format!("store: garbled: a read refused without a word: {text}"),
        ),
        None => store_failed(rc as i32, "", &line),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A refusal inside a batch is read as the same refusal of the single call:
    /// the store writes the word without the `store: ` of its standard error, and
    /// the rc and word must still match, or a `busy` row ends the poll.
    #[test]
    fn a_refusal_in_a_batch_reads_as_the_single_call_reads_it() {
        let cases = [
            (1, "busy park-show: database is locked"),
            (1, "conflict #7: the park moved"),
            (1, "input #7: no such question"),
            (78, "corrupt park-show: file is not a database"),
            (78, "unreadable park-show: permission denied"),
            (78, "future park-show: the database has schema 99"),
            (78, "missing park-show"),
            (64, "usage park-show: --x is not a flag"),
        ];
        for (rc, out) in cases {
            let batch = batch_answer(json!({"api": 1, "rc": rc, "out": out}));
            let alone = Ran {
                status: Some(rc),
                out: String::new(),
                err: format!("store: {out}\n"),
                truncated: false,
                unread: false,
            };
            let (rc1, word1, _) =
                store_failure("park-show", &alone, Duration::from_secs(5), "store").unwrap();
            assert_eq!(batch["failed"], true, "{out}: {batch}");
            assert_eq!(batch["rc"], rc1, "{out}: {batch}");
            assert_eq!(batch["word"], word1.as_str(), "{out}: {batch}");
        }
        let busy = batch_answer(json!({"rc": 1, "out": "busy park-show: database is locked"}));
        assert_eq!(busy["rc"], 1, "a busy row skips one issue: {busy}");
        assert_eq!(busy["word"], "busy");
        assert_eq!(busy["line"], "store: busy park-show: database is locked");
        // A line that already carries the prefix is not given a second one.
        let said = batch_answer(json!({"rc": 1, "out": "store: busy park-show"}));
        assert_eq!(said["word"], "busy");
        assert_eq!(said["line"], "store: busy park-show");
    }

    /// The store that cannot be used, and an answer that is no answer, keep the
    /// 78 that ends the poll.
    #[test]
    fn a_batch_answer_that_names_no_word_is_garbled() {
        let unusable = batch_answer(json!({"rc": 78, "out": "corrupt park-show: not a database"}));
        assert_eq!(unusable["rc"], 78, "{unusable}");
        assert_eq!(unusable["word"], "corrupt");
        for a in [
            json!({"rc": 1, "out": "#7: no word"}),
            json!({"rc": 1, "out": ""}),
            json!({"rc": 1}),
            json!({"out": "busy park-show"}),
            json!({"rc": 0, "out": "not json"}),
        ] {
            let v = batch_answer(a.clone());
            assert_eq!(v["rc"], 78, "{a}: {v}");
            assert_eq!(v["word"], "garbled", "{a}: {v}");
        }
        let read = batch_answer(json!({"rc": 0, "out": "{\"api\":1,\"ok\":true}"}));
        assert_eq!(read["ok"], true, "{read}");
    }
}
