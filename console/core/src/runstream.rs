//! One line of the cycle's progress stream, as every reader reads it.
//!
//! pi-rukas 1.0 work-classic writes each event inside a log line: the
//! outer line is kind `log`, and the event is a v 1 line of its own, in
//! the `message` text. A reader that reads the outer line sees a log
//! where an event is: no step line and an escaped event as the notice.
//! So every reader of the stream calls [`unwrap`] before it reads, and
//! all of them read the same event.

use std::borrow::Cow;

/// The line a reader reads: when `line` is a v 1 log line whose
/// `message` is itself a v 1 JSON object, that message's text, with its
/// end newline taken off; `line` itself for any other line. One level
/// only: a wrapped plain log says `log` inside too and stays a log, and
/// pi-rukas never wraps twice.
pub fn unwrap(line: &str) -> Cow<'_, str> {
    let outer = match serde_json::from_str::<serde_json::Value>(line) {
        Ok(outer) => outer,
        Err(_) => return Cow::Borrowed(line),
    };
    if outer["v"].as_u64() != Some(1) || outer["kind"].as_str() != Some("log") {
        return Cow::Borrowed(line);
    }
    let message = match outer["message"].as_str() {
        Some(message) => message,
        None => return Cow::Borrowed(line),
    };
    let inner = message.strip_suffix('\n').unwrap_or(message);
    match serde_json::from_str::<serde_json::Value>(inner) {
        // The message text is unescaped out of the outer line, so the
        // inner text is a copy and not a slice of `line`.
        Ok(v) if v.is_object() && v["v"].as_u64() == Some(1) => Cow::Owned(inner.to_string()),
        _ => Cow::Borrowed(line),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(inner: &str) -> String {
        format!(
            "{{\"v\":1,\"kind\":\"log\",\"at\":\"2026-12-09T22:57:48.954Z\",\"message\":{}}}",
            serde_json::Value::String(inner.to_string())
        )
    }

    #[test]
    fn an_event_in_a_log_line_reads_as_the_event() {
        let inner = "{\"v\":1,\"kind\":\"step-started\",\"event\":{\"step\":\"explore\"}}";
        assert_eq!(unwrap(&wrapped(inner)), inner);
    }

    #[test]
    fn a_plain_log_line_stays_itself() {
        let line = wrapped("plain words");
        assert_eq!(unwrap(&line), line);
        // A wrapped plain log says `log` inside too, and stays a log.
        let inner = "{\"v\":1,\"kind\":\"log\",\"message\":\"still words\"}";
        let line = wrapped(inner);
        assert_eq!(unwrap(&line), inner);
    }

    #[test]
    fn only_a_v_1_object_inside_is_an_event() {
        for inner in [
            "1",
            "[1]",
            "null",
            "{\"v\":2,\"kind\":\"step-started\"}",
            "{\"kind\":\"step-started\"}",
        ] {
            let line = wrapped(inner);
            assert_eq!(unwrap(&line), line, "{inner}");
        }
    }

    #[test]
    fn only_a_v_1_log_line_outside_holds_an_event() {
        let inner = "{\"v\":1,\"kind\":\"x\"}";
        assert_eq!(
            unwrap(&format!(
                "{{\"v\":2,\"kind\":\"log\",\"message\":\"{inner}\"}}"
            )),
            format!("{{\"v\":2,\"kind\":\"log\",\"message\":\"{inner}\"}}")
        );
        // A line that is not a wrapper keeps its own kind.
        let cap = format!(
            "{{\"v\":1,\"kind\":\"cap-hit\",\"message\":\"{}\"}}",
            serde_json::Value::String(wrapped(inner))
        );
        assert_eq!(unwrap(&cap), cap);
    }

    #[test]
    fn a_line_that_is_no_json_stays_itself() {
        for line in ["", "not json", "{", "{\"v\":1"] {
            assert_eq!(unwrap(line), line);
        }
    }

    #[test]
    fn a_message_that_is_no_string_is_no_wrapper() {
        let line = "{\"v\":1,\"kind\":\"log\",\"message\":7}";
        assert_eq!(unwrap(line), line);
        let line = "{\"v\":1,\"kind\":\"log\",\"message\":{\"v\":1,\"kind\":\"x\"}}";
        assert_eq!(unwrap(line), line);
    }

    #[test]
    fn the_end_newline_of_the_inner_text_comes_off() {
        let line = wrapped("{\"v\":1,\"kind\":\"x\"}\n");
        assert_eq!(unwrap(&line), "{\"v\":1,\"kind\":\"x\"}");
    }

    #[test]
    fn one_level_only_is_taken_off() {
        let twice = wrapped(&wrapped("{\"v\":1,\"kind\":\"step-started\"}"));
        let once = unwrap(&twice);
        assert!(once.starts_with("{\"v\":1,\"kind\":\"log\""));
        assert_eq!(
            unwrap(&unwrap(&once)),
            "{\"v\":1,\"kind\":\"step-started\"}"
        );
    }
}
