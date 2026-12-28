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
