//! The head of a request, read strictly. What two readers of HTTP could take
//! in two ways is refused, and no error says what stood there.

/// What the server takes of a request. No `Debug`: it holds the key.
pub(crate) struct Head<'a> {
    pub(crate) method: &'a str,
    pub(crate) path: &'a str,
    pub(crate) query: Option<&'a str>,
    pub(crate) authorization: Option<&'a str>,
    /// It has an `Origin`, which only a web page sends.
    pub(crate) from_page: bool,
}

/// A character of a method or of a header's name (RFC 9110, 5.6.2).
fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

impl<'a> Head<'a> {
    /// None for anything but the head of one HTTP/1.1 request with no body.
    /// `head` is without its blank line.
    pub(crate) fn read(head: &'a [u8]) -> Option<Head<'a>> {
        let text = std::str::from_utf8(head).ok()?;
        let mut lines = text.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, target) = (first.next()?, first.next()?);
        let is_plain = !target.is_empty() && target.bytes().all(|b| b.is_ascii_graphic());
        if first.next() != Some("HTTP/1.1") || first.next().is_some() {
            return None;
        }
        if !is_token(method) || !is_plain {
            return None;
        }
        let (mut host, mut authorization, mut from_page) = (false, None, false);
        for line in lines {
            let (name, value) = line.split_once(':')?;
            let value = value.trim_matches([' ', '\t']);
            if !is_token(name) || value.chars().any(|c| c.is_control() && c != '\t') {
                return None;
            }
            let is = |other: &str| name.eq_ignore_ascii_case(other);
            if is("Host") {
                if std::mem::replace(&mut host, true) {
                    return None;
                }
            } else if is("Authorization") {
                if authorization.replace(value).is_some() {
                    return None;
                }
            } else if is("Origin") {
                from_page = true;
            } else if is("Transfer-Encoding") || is("Content-Length") && value != "0" {
                return None;
            }
        }
        let (path, query) = match target.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (target, None),
        };
        host.then_some(Head {
            method,
            path,
            query,
            authorization,
            from_page,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "GET /v1/events?limit=5 HTTP/1.1\r\nHost: a";

    #[test]
    fn a_plain_request_is_read() {
        let more = "\r\nauthorization: \tBearer x \r\nContent-Length: 0\r\nX: \u{fc}\r\nY:";
        let text = GOOD.to_string() + more;
        let Some(head) = Head::read(text.as_bytes()) else {
            panic!("it was refused");
        };
        assert_eq!((head.method, head.path), ("GET", "/v1/events"));
        assert_eq!(head.query, Some("limit=5"));
        assert_eq!(head.authorization, Some("Bearer x"));
        assert!(!head.from_page);
    }

    // Harm: a proxy in front reads one request and the factory another.
    #[test]
    fn what_two_readers_could_take_in_two_ways_is_refused() {
        assert!(Head::read(GOOD.as_bytes()).is_some());
        for first in [
            "",
            "GET /",
            "GET / HTTP/1.0",
            "GET / HTTP/2",
            "GET / http/1.1",
            "GET  / HTTP/1.1",
            "GET / HTTP/1.1 ",
            " GET / HTTP/1.1",
            "GET /a b HTTP/1.1",
            "GET /\u{fc} HTTP/1.1",
            "GET /\t HTTP/1.1",
            "G(T / HTTP/1.1",
            " / HTTP/1.1",
        ] {
            let head = format!("{first}\r\nHost: a");
            assert!(Head::read(head.as_bytes()).is_none(), "{first:?}");
        }
        for more in [
            "Host: a",
            "Transfer-Encoding: chunked",
            "transfer-encoding: identity",
            "Content-Length: 1",
            "Content-Length: 00",
            "Content-Length: ",
            "Content-Length: 0, 0",
            "Authorization: a\r\nauthorization: a",
            "no colon",
            " folded: a",
            "a\r\n b",
            "Name : a",
            ": a",
            "N(me: a",
            "A: b\nC: d",
            "A: b\rC: d",
            "A: \0",
            "",
        ] {
            let head = format!("{GOOD}\r\n{more}");
            assert!(Head::read(head.as_bytes()).is_none(), "{more:?}");
        }
        assert!(Head::read(b"GET / HTTP/1.1").is_none(), "no host");
        assert!(Head::read(b"GET / HTTP/1.1\r\nHost: a\r\nA: \xff").is_none());
    }
}
